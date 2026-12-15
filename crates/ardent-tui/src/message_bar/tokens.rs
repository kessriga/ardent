use std::ops::Range;

use ardent_core::commands::{Command, CommandError};

use crate::create::arguments::Arguments;

pub(super) struct Tokens {
    values: Vec<String>,
    index: usize,
    range: Range<usize>,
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

        while let Some(&(begin, c)) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
                continue;
            }
            let mut value = String::new();
            while let Some(&(_, c)) = chars.peek() {
                if !quoted && c.is_whitespace() {
                    break;
                }
                chars.next();
                match c {
                    '"' => quoted = !quoted,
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
            }
            values.push(value);
        }
        Self {
            values,
            index,
            range,
            quoted,
        }
    }

    pub fn current(&self) -> (usize, &str) {
        let query = self
            .values
            .get(self.index)
            .filter(|_| !self.range.is_empty());
        (self.index, query.map_or("", String::as_str))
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

    fn encode(value: &str) -> String {
        let mut token = String::new();
        if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c == '"') {
            token.push('"');
            for c in value.chars() {
                if matches!(c, '"' | '\\') {
                    token.push('\\');
                }
                token.push(c);
            }
            token.push('"');
        } else {
            token.push_str(value);
        }
        token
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

    pub fn insert(&self, input: &mut Arguments, value: &str) {
        let mut token = Self::encode(value);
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
            assert_eq!(tokens.current(), (1, "до"));
            tokens.insert(&mut input, value);
            let after = Tokens::parse(&input);
            assert!(!after.quoted);
            assert_eq!(after.values, ["demo.set", value, "old"]);
            assert!(input.values[0].is_char_boundary(input.caret));
        }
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
