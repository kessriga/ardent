use std::cell::OnceCell;
use std::io::{self, IsTerminal};

use console::{Key, Term};

use crate::plugin::{Package, Scope, dependencies::Resolution};
use std::collections::BTreeMap;

pub(crate) fn dependencies(rows: &[Row], installed: &BTreeMap<String, Package>) -> Resolution {
    Resolution::resolve(
        rows.iter()
            .filter(|row| row.checked && !row.missing)
            .map(|row| row.name.as_str()),
        |name| Ok(installed.get(name).cloned()),
    )
}

#[cfg(unix)]
mod unix_keys;

pub(crate) struct Row {
    pub name: String,
    pub checked: bool,
    pub missing: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Mode<'a> {
    Enable(&'a BTreeMap<String, Package>),
    Packages,
}

enum Menu<'a> {
    Scope,
    Checklist {
        rows: &'a mut [Row],
        installed: Vec<bool>,
        mode: Mode<'a>,
        requirements: OnceCell<Resolution>,
    },
}

impl Menu<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Scope => 2,
            Self::Checklist { rows, .. } => rows.len(),
        }
    }

    fn label(&self, index: usize, width: usize) -> String {
        match self {
            Self::Scope => {
                let names = if width > 22 {
                    ["For my user account", "In this project"]
                } else {
                    ["Per-user", "Per-project"]
                };
                names[index].to_owned()
            }
            Self::Checklist {
                rows,
                installed,
                mode,
                requirements,
            } => {
                let row = &rows[index];
                if !row.missing
                    && let Mode::Enable(packages) = mode
                    && let Some(parents) = requirements
                        .get_or_init(|| dependencies(rows, packages))
                        .required_by
                        .get(&row.name)
                {
                    let explicit = if row.checked { "selected, " } else { "" };
                    let names = parents.iter().cloned().collect::<Vec<_>>().join(", ");
                    let label = format!("[x] {} ({explicit}required by {names})", row.name);
                    return label.chars().take(width.saturating_sub(3)).collect();
                }
                let mark = if row.checked { "[x]" } else { "[ ]" };
                let suffix = if row.missing {
                    " missing"
                } else if matches!(mode, Mode::Packages) && installed[index] && !row.checked {
                    " Remove"
                } else {
                    ""
                };
                // Keep the checkbox and the pending action visible when a plugin has a long name.
                let budget = width.saturating_sub(2 + mark.len() + 1 + suffix.len());
                if row.name.len() > budget {
                    let prefix: String = row.name.chars().take(budget.saturating_sub(1)).collect();
                    format!("{mark} {prefix}~{suffix}")
                } else {
                    format!("{mark} {}{suffix}", row.name)
                }
            }
        }
    }

    fn toggle(&mut self, index: usize) {
        if let Self::Checklist {
            rows, requirements, ..
        } = self
            && let Some(row) = rows.get_mut(index)
            && !row.missing
        {
            requirements.take();
            row.checked = !row.checked;
        }
    }

    fn toggle_all(&mut self) {
        if let Self::Checklist {
            rows, requirements, ..
        } = self
        {
            requirements.take();
            let check = rows.iter().any(|row| !row.missing && !row.checked);
            for row in rows.iter_mut().filter(|row| !row.missing) {
                row.checked = check;
            }
        }
    }
}

pub(crate) fn require_terminal(command: &str) -> Result<(), String> {
    if io::stdin().is_terminal() && Term::stderr().is_term() {
        Ok(())
    } else {
        Err(format!("ardent {command} requires an interactive terminal"))
    }
}

pub(crate) fn scope() -> Result<Scope, String> {
    require_terminal("plugin")?;
    choose("Where should Ardent manage plugins?", Menu::Scope).map(|index| {
        if index == 1 {
            Scope::Project
        } else {
            Scope::User
        }
    })
}

pub(crate) fn checklist(title: &str, rows: &mut [Row], mode: Mode<'_>) -> Result<(), String> {
    let installed = rows.iter().map(|row| row.checked).collect();
    choose(
        title,
        Menu::Checklist {
            requirements: OnceCell::new(),
            rows,
            installed,
            mode,
        },
    )
    .map(|_| ())
}

fn choose(title: &str, mut menu: Menu<'_>) -> Result<usize, String> {
    let term = Term::stderr();
    #[cfg(windows)]
    if winapi_util::file::typ(io::stdin())
        .map_err(|err| err.to_string())?
        .is_pipe()
    {
        return numbered_menu(title, menu, io::stdin().lock(), io::stderr().lock())
            .map_err(|err| err.to_string())?
            .ok_or_else(|| "plugin selection cancelled".into());
    }
    let interact = |keys: &mut dyn FnMut() -> io::Result<Key>| -> io::Result<Option<usize>> {
        term.write_line(title)?;
        if matches!(menu, Menu::Scope) {
            term.write_line("Use arrows to move, Enter to confirm, q to cancel.")?;
        } else {
            term.write_line("Use arrows to move, Space to toggle, Enter to confirm, q to cancel.")?;
        }
        let mut focus = 0;
        loop {
            let lines = draw(&term, &menu, focus)?;
            let count = menu.len();
            match keys()? {
                Key::Enter => {
                    term.write_line("")?;
                    return Ok(Some(focus));
                }
                Key::Char('q') | Key::Escape | Key::CtrlC => {
                    term.write_line("")?;
                    return Ok(None);
                }
                Key::ArrowUp | Key::ArrowLeft | Key::BackTab | Key::Char('k') if count > 0 => {
                    focus = (focus + count - 1) % count
                }
                Key::ArrowDown | Key::ArrowRight | Key::Tab | Key::Char('j') if count > 0 => {
                    focus = (focus + 1) % count
                }
                Key::Char(' ') => menu.toggle(focus),
                Key::Char('a') => menu.toggle_all(),
                _ => {}
            }
            term.clear_line()?;
            term.clear_last_lines(lines - 1)?;
        }
    };
    #[cfg(unix)]
    let result = unix_keys::with_raw_input(interact);
    #[cfg(not(unix))]
    let result = {
        let mut interact = interact;
        interact(&mut || term.read_key_raw())
    };
    result
        .map_err(|err| format!("cannot read plugin selection: {err}"))?
        .ok_or_else(|| "plugin selection cancelled".into())
}

fn draw(term: &Term, menu: &Menu<'_>, focus: usize) -> io::Result<usize> {
    let (height, width) = term.size();
    if menu.len() == 0 {
        term.write_str("(none)")?;
        return Ok(1);
    }
    let mut lines = 0;
    for index in 0..menu.len() {
        if menu.len() > usize::from(height) && index != focus {
            continue;
        }
        let label = menu.label(index, usize::from(width));
        let pointer = if index == focus { '>' } else { ' ' };
        let separator = if label.len() + 2 >= usize::from(width) {
            ""
        } else {
            " "
        };
        let row = format!("{pointer}{separator}{label}");
        if row.len() >= usize::from(width) {
            return Err(io::Error::other(
                "terminal is too narrow for the plugin picker",
            ));
        }
        if lines > 0 {
            term.write_line("")?;
        }
        term.write_str(&row)?;
        lines += 1;
    }
    Ok(lines)
}

#[cfg(any(windows, test))]
fn numbered_menu(
    title: &str,
    mut menu: Menu<'_>,
    mut input: impl io::BufRead,
    mut output: impl io::Write,
) -> io::Result<Option<usize>> {
    writeln!(output, "{title}")?;
    loop {
        for index in 0..menu.len() {
            writeln!(output, "{}. {}", index + 1, menu.label(index, usize::MAX))?;
        }
        if matches!(menu, Menu::Scope) {
            write!(output, "Choose a scope (Enter for user, q to cancel): ")?;
        } else {
            write!(
                output,
                "Enter a number to toggle, Enter to confirm, q to cancel: "
            )?;
        }
        output.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 || matches!(line.trim(), "q" | "\u{3}" | "\u{1b}") {
            return Ok(None);
        }
        if line.trim().is_empty() {
            return Ok(Some(0));
        }
        if let Ok(number) = line.trim().parse::<usize>()
            && (1..=menu.len()).contains(&number)
        {
            if matches!(menu, Menu::Scope) {
                return Ok(Some(number - 1));
            }
            menu.toggle(number - 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_fits_a_narrow_row_with_its_pending_action() {
        let mut rows = [Row {
            name: "long-plugin-name".repeat(8),
            checked: false,
            missing: false,
        }];
        let menu = Menu::Checklist {
            requirements: OnceCell::new(),
            rows: &mut rows,
            installed: vec![true],
            mode: Mode::Packages,
        };
        let label = menu.label(0, 20);
        assert!(label.len() + 1 < 20);
        assert!(label.starts_with("[ ] long"));
        assert!(label.ends_with("~ Remove"));
    }

    #[test]
    fn numbered_removal_is_visible_before_confirmation() -> io::Result<()> {
        let mut rows = [Row {
            name: "rust".into(),
            checked: true,
            missing: false,
        }];
        let menu = Menu::Checklist {
            requirements: OnceCell::new(),
            rows: &mut rows,
            installed: vec![true],
            mode: Mode::Packages,
        };
        let mut output = Vec::new();
        assert_eq!(
            numbered_menu("User plugins", menu, &b"1\n\n"[..], &mut output)?,
            Some(0)
        );
        assert!(String::from_utf8_lossy(&output).contains("[ ] rust Remove"));
        assert!(!rows[0].checked);
        Ok(())
    }
}
