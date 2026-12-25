use std::ops::Range;

use ardent_core::actions::creation_flag;
use ardent_core::commands::{Command, CommandError, Target};

use crate::create::arguments::Arguments;

#[derive(PartialEq)]
pub(super) enum CompletionTarget {
    Command,
    Argument(usize),
    Flag { used: Vec<String> },
    Value(String),
}

pub(super) struct Completion<'a> {
    pub target: CompletionTarget,
    pub query: &'a str,
    range: Range<usize>,
    encoding: Encoding,
}

enum Encoding {
    Token,
    QuotedName,
    QuotedValue,
}

struct Assignment {
    name: Range<usize>,
    value: Range<usize>,
    quoted: bool,
}

pub(super) struct Tokens {
    values: Vec<String>,
    index: usize,
    range: Range<usize>,
    assignment: Option<Assignment>,
    quoted: bool,
}

impl Tokens {
    pub fn parse(input: &Arguments) -> Self {
        let text = &input.values[0];
        let body = text.trim_start().strip_prefix('>').unwrap_or_default();
        let start = text.len() - body.len();
        let caret = input.caret.max(start);
        let mut chars = text
            .char_indices()
            .skip_while(|(i, _)| *i < start)
            .peekable();
        let mut values = Vec::new();
        let mut quoted = false;
        let mut index = 0;
        let mut range = caret..caret;
        let mut assignment = None;

        while let Some(&(begin, c)) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
                continue;
            }
            let mut value = String::new();
            let mut separator = None;
            while let Some(&(offset, c)) = chars.peek() {
                if !quoted && c.is_whitespace() {
                    break;
                }
                chars.next();
                match c {
                    '"' => quoted = !quoted,
                    '=' if separator.is_none()
                        && value.starts_with("--")
                        && creation_flag::accepts_separator(&value) =>
                    {
                        separator = Some((offset, quoted));
                        value.push(c);
                    }
                    '\\' if quoted
                        && chars.peek().is_some_and(|(_, c)| matches!(c, '"' | '\\')) =>
                    {
                        if let Some((_, escaped)) = chars.next() {
                            value.push(escaped);
                        }
                    }
                    _ => value.push(c),
                }
            }
            let end = chars.peek().map_or(text.len(), |(pos, _)| *pos);
            if caret > end {
                index += 1;
            } else if caret >= begin {
                range = begin..end;
                assignment = separator.map(|(offset, quoted)| Assignment {
                    name: begin..offset,
                    value: offset + 1..end,
                    quoted,
                });
            }
            values.push(value);
        }
        Self {
            values,
            index,
            range,
            assignment,
            quoted,
        }
    }

    pub fn completion(&self, input: &Arguments, commands: &[Command]) -> Completion<'_> {
        let query = self
            .values
            .get(self.index)
            .filter(|_| !self.range.is_empty())
            .map_or("", String::as_str);
        let range = self.range.clone();
        let target = match self.index {
            0 => CompletionTarget::Command,
            2.. if matches!(
                self.command(commands).map(Command::target),
                Ok(Target::Create { .. })
            ) =>
            {
                return self.creation_completion(input, query);
            }
            index => CompletionTarget::Argument(index - 1),
        };
        Completion {
            target,
            query,
            range,
            encoding: Encoding::Token,
        }
    }

    fn creation_completion<'a>(&self, input: &Arguments, query: &'a str) -> Completion<'a> {
        let mut range = self.range.clone();
        let mut flag = query;
        let mut encoding = Encoding::Token;
        if let Some(assignment) = &self.assignment
            && let (name, Some(value)) = creation_flag::split(query)
            && let Some(key) = name.strip_prefix("--")
        {
            if input.caret >= assignment.value.start {
                return Completion {
                    target: CompletionTarget::Value(key.to_owned()),
                    query: value,
                    range: assignment.value.clone(),
                    encoding: if assignment.quoted {
                        Encoding::QuotedValue
                    } else {
                        Encoding::Token
                    },
                };
            }
            flag = name;
            range = assignment.name.clone();
            if assignment.quoted {
                encoding = Encoding::QuotedName;
            }
        } else if !query.starts_with("--")
            && let Some(name) = self.values[self.index - 1].strip_prefix("--")
            && creation_flag::split(name).1.is_none()
        {
            return Completion {
                target: CompletionTarget::Value(name.to_owned()),
                query,
                range,
                encoding: Encoding::Token,
            };
        }
        let used = self
            .values
            .iter()
            .enumerate()
            .skip(2)
            .filter(|(index, _)| *index != self.index || self.range.is_empty())
            .filter_map(|(_, token)| token.strip_prefix("--"))
            .map(|name| creation_flag::split(name).0.to_owned())
            .collect();
        Completion {
            target: CompletionTarget::Flag { used },
            query: flag,
            range,
            encoding,
        }
    }

    pub fn child(&self) -> Option<&str> {
        self.values.get(1).map(String::as_str)
    }

    pub fn incomplete_name(&self, commands: &[Command]) -> bool {
        let [name] = self.values.as_slice() else {
            return false;
        };
        if self.quoted || name.is_empty() {
            return false;
        }
        let mut prefix = false;
        for command in commands {
            let id = command.id().as_str();
            let short = id.rsplit('.').next().unwrap_or(id);
            if id == name || short == name {
                return false;
            }
            prefix |= id.starts_with(name) || short.starts_with(name);
        }
        prefix
    }

    pub fn command<'a>(&self, commands: &'a [Command]) -> Result<&'a Command, CommandError> {
        let Some(name) = self.values.first().filter(|name| !name.is_empty()) else {
            return Err(CommandError::Arguments(
                "Enter a command name after >".into(),
            ));
        };
        let mut matches = commands.iter().filter(|cmd| {
            let id = cmd.id().as_str();
            id == name || id.rsplit('.').next() == Some(name.as_str())
        });
        let Some(first) = matches.next() else {
            return Err(CommandError::Arguments(format!(
                "Unknown or unavailable command >{name} for this selection"
            )));
        };
        if let Some(second) = matches.next() {
            let names = [first, second]
                .into_iter()
                .chain(matches)
                .map(|cmd| cmd.id().to_string())
                .collect::<Vec<_>>();
            return Err(CommandError::Arguments(format!(
                "Ambiguous command >{name}. Choose {}",
                names.join(" or ")
            )));
        }
        Ok(first)
    }

    pub fn invocation(
        mut self,
        commands: &[Command],
    ) -> Result<(Command, Vec<String>), CommandError> {
        if self.quoted {
            return Err(CommandError::Arguments(
                "Close the quoted argument before running the command".into(),
            ));
        }
        let command = self.command(commands)?.clone();
        Ok((command, self.values.split_off(1)))
    }

    pub(super) fn encode(value: &str) -> String {
        if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c == '"') {
            format!("\"{}\"", escape(value))
        } else {
            value.to_owned()
        }
    }

    pub fn replace_arguments(input: &mut Arguments, values: &[String]) {
        let tokens = Self::parse(input);
        let Some(name) = tokens.values.first() else {
            return;
        };
        let text = &mut input.values[0];
        *text = format!(">{name}");
        for value in values {
            text.push(' ');
            text.push_str(&Self::encode(value));
        }
        input.caret = text.len();
    }
}

fn escape(value: &str) -> String {
    let mut escaped = String::new();
    for c in value.chars() {
        if matches!(c, '"' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

impl Completion<'_> {
    pub fn insert(&self, input: &mut Arguments, value: &str) {
        let mut token = match self.encoding {
            Encoding::Token => Tokens::encode(value),
            Encoding::QuotedName => format!("\"{}", escape(value)),
            Encoding::QuotedValue => format!("{}\"", escape(value)),
        };
        if self.range.is_empty()
            && self.range.end < input.values[0].len()
            && !input.values[0][self.range.end..].starts_with(char::is_whitespace)
        {
            token.push(' ');
        }
        input.values[0].replace_range(self.range.clone(), &token);
        input.caret = self.range.start + token.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_round_trips_quoted_values_at_a_unicode_cursor() {
        for value in ["", "ready for review", "no-space", "два слова", "a\\b\"c"] {
            let mut input = Arguments::text_field();
            input.values[0] = "  >demo.set  до old".into();
            input.caret = "  >demo.set  до".len();
            let tokens = Tokens::parse(&input);
            let completion = tokens.completion(&input, &[]);
            assert_eq!(completion.query, "до");
            completion.insert(&mut input, value);
            let after = Tokens::parse(&input);
            assert!(!after.quoted);
            assert_eq!(after.values, ["demo.set", value, "old"]);
            assert!(input.values[0].is_char_boundary(input.caret));
        }
    }

    #[test]
    fn quoted_assignment_keeps_the_other_side_and_adjacent_arguments() {
        let mut input = Arguments::text_field();
        input.values[0] = r#">create demo.item "--na=два слова=\"x\"" --rank=4"#.into();
        input.caret = input.values[0].find('=').expect("separator");
        let tokens = Tokens::parse(&input);
        let name = tokens.creation_completion(&input, &tokens.values[2]);
        assert_eq!(name.query, "--na");
        name.insert(&mut input, "--name");
        assert_eq!(
            input.values[0],
            r#">create demo.item "--name=два слова=\"x\"" --rank=4"#
        );
        input.caret += 1;
        let tokens = Tokens::parse(&input);
        let value = tokens.creation_completion(&input, &tokens.values[2]);
        assert_eq!(value.query, "два слова=\"x\"");
        value.insert(&mut input, "a=b\\c \"д\"");
        let after = Tokens::parse(&input);
        assert!(!after.quoted);
        assert_eq!(
            after.values,
            ["create", "demo.item", "--name=a=b\\c \"д\"", "--rank=4"]
        );
    }

    #[test]
    fn completion_skips_escaped_equals_in_paths_and_keeps_the_value_intact() {
        let mut input = Arguments::text_field();
        input.values[0] =
            r#">create demo.item "--name\=я/demo.note=old=value" --other\=x/note next"#.into();
        input.caret = input.values[0].find("old").expect("value");
        let tokens = Tokens::parse(&input);
        let value = tokens.creation_completion(&input, &tokens.values[2]);
        assert_eq!(value.query, "old=value");
        value.insert(&mut input, "new = value");
        assert_eq!(
            input.values[0],
            r#">create demo.item "--name\=я/demo.note=new = value" --other\=x/note next"#
        );
        input.caret = input.values[0].len();
        let tokens = Tokens::parse(&input);
        let value = tokens.creation_completion(&input, &tokens.values[4]);
        assert!(matches!(value.target, CompletionTarget::Value(_)));
        input.values[0].push(' ');
        input.caret += 1;
        let tokens = Tokens::parse(&input);
        let flags = tokens.creation_completion(&input, "");
        let CompletionTarget::Flag { used } = flags.target else {
            unreachable!()
        };
        assert_eq!(used, [r"name\=я/demo.note", r"other\=x/note"]);
    }

    #[test]
    fn empty_argument_and_unfinished_quote_are_distinct() {
        let mut input = Arguments::text_field();
        input.values[0] = ">x \"\" \"unfinished".into();
        let tokens = Tokens::parse(&input);
        assert_eq!(tokens.values, ["x", "", "unfinished"]);
        assert!(tokens.quoted);
        assert!(tokens.invocation(&[]).is_err());
    }
}
