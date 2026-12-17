//! Tree connectors use display order before the viewport clips the list.
use ratatui::style::Color;
use ratatui::text::{Line, Span};

struct Branch {
    parent: Option<usize>,
    more: bool,
}

pub(crate) struct Branches(Vec<Branch>);

impl Branches {
    pub(crate) fn new(depths: impl Iterator<Item = usize>) -> Self {
        let mut rows: Vec<Branch> = Vec::with_capacity(depths.size_hint().0);
        let mut path: Vec<usize> = Vec::new();
        for depth in depths {
            if let Some(&previous) = path.get(depth) {
                rows[previous].more = true;
            }
            path.truncate(depth);
            rows.push(Branch {
                parent: path.last().copied(),
                more: false,
            });
            path.push(rows.len() - 1);
        }
        Self(rows)
    }

    pub(crate) fn siblings(&self, mut index: usize) -> impl Iterator<Item = bool> + '_ {
        std::iter::from_fn(move || {
            let row = &self.0[index];
            index = row.parent?;
            Some(row.more)
        })
    }

    pub(crate) fn guides(&self, index: usize, limit: usize) -> Guides {
        Guides::new(self.siblings(index), limit)
    }
}

pub(crate) struct Guides {
    levels: Vec<bool>,
    pub(crate) width: usize,
}

impl Guides {
    /// Start with the row itself so the nearest connectors survive clipping.
    pub(crate) fn new(siblings: impl Iterator<Item = bool>, limit: usize) -> Self {
        let levels: Vec<_> = siblings.take(limit.div_ceil(2)).collect();
        let width = limit.min(2 * levels.len());
        Self { levels, width }
    }

    pub(crate) fn child(&self, more: bool, limit: usize) -> Self {
        Self::new(
            std::iter::once(more).chain(self.levels.iter().copied()),
            limit.min(self.width + 2),
        )
    }

    pub(crate) fn line(&self, mut line: Line<'static>, offset: usize) -> Line<'static> {
        if self.width == 0 {
            return line;
        }
        let mut prefix = " ".repeat(self.width % 2);
        for (index, &more) in self.levels[..self.width / 2].iter().enumerate().rev() {
            prefix.push_str(match (index == 0 && offset == 0, more) {
                (true, true) => "├─",
                (true, false) => "└─",
                (false, true) => "│ ",
                (false, false) => "  ",
            });
        }
        line.spans.insert(0, Span::styled(prefix, Color::DarkGray));
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_children_and_continuations_keep_only_complete_inner_connectors() {
        let branches = Branches::new([0, 1, 2, 2, 1, 2, 0].into_iter());
        let row = |index, limit, offset| {
            branches
                .guides(index, limit)
                .line(Line::raw("x"), offset)
                .to_string()
        };
        assert_eq!(row(0, 8, 0), "x");
        assert_eq!(row(1, 8, 0), "├─x");
        assert_eq!(row(2, 8, 0), "│ ├─x");
        assert_eq!(row(2, 8, 1), "│ │ x");
        assert_eq!(row(3, 8, 0), "│ └─x");
        assert_eq!(row(3, 8, 1), "│   x");
        assert_eq!(row(4, 8, 0), "└─x");
        assert_eq!(row(5, 8, 0), "  └─x");
        assert_eq!(row(3, 3, 0), " └─x");
        assert_eq!(row(3, 2, 0), "└─x");
        assert_eq!(row(3, 1, 0), " x");
        assert_eq!(row(3, 0, 0), "x");
    }
}
