use std::cell::RefCell;

use unicode_segmentation::UnicodeSegmentation;

use super::rows::{self, Position, Row, RowIndex};

#[derive(Default)]
pub(crate) struct ReadingCursor {
    index: RefCell<RowIndex>,
    /// Byte offset in the decoded passage, independent of terminal width.
    offset: Option<usize>,
    /// Preserve the goal across short rows at this wrap width.
    preferred_column: Option<(usize, usize)>,
}

#[derive(Clone, Copy)]
pub(crate) enum Motion {
    Left,
    Right,
    Up,
    Down,
    HalfUp,
    HalfDown,
    PageUp,
    PageDown,
}

impl Motion {
    fn row_from(self, row: usize, height: usize) -> Option<usize> {
        let half = (height / 2).max(1);
        match self {
            Self::Up => Some(row.saturating_sub(1)),
            Self::Down => Some(row.saturating_add(1)),
            Self::HalfUp => Some(row.saturating_sub(half)),
            Self::HalfDown => Some(row.saturating_add(half)),
            Self::PageUp => Some(row.saturating_sub(height)),
            Self::PageDown => Some(row.saturating_add(height)),
            Self::Left | Self::Right => None,
        }
    }

    fn pages(self) -> bool {
        matches!(
            self,
            Self::HalfUp | Self::HalfDown | Self::PageUp | Self::PageDown
        )
    }
}

impl ReadingCursor {
    pub(crate) fn with_indent(indent: usize) -> Self {
        let mut cursor = Self::default();
        cursor.index.get_mut().indent = indent;
        cursor
    }

    pub(super) fn seek_row(&mut self, text: &str, width: usize, row: usize) {
        self.offset = self
            .locate(text, width, Position::Row(row))
            .map(|(_, row)| row.at_column(0));
        self.preferred_column = None;
    }

    fn locate<'a>(
        &self,
        text: &'a str,
        width: usize,
        position: Position,
    ) -> Option<(usize, Row<'a>)> {
        rows::indexed_rows(&self.index, text, width, position)
            .take_while(|(i, row)| match position {
                Position::Byte(byte) => row.start <= byte,
                Position::Row(number) => *i <= number,
            })
            .last()
    }

    pub(super) fn visible_rows<'a>(
        &'a self,
        text: &'a str,
        width: usize,
        start: usize,
    ) -> impl Iterator<Item = Row<'a>> {
        rows::visible_rows(&self.index, text, width, start)
    }

    pub(super) fn view(
        &self,
        text: &str,
        width: usize,
        height: usize,
        scroll: usize,
    ) -> Option<(usize, usize, usize)> {
        let (index, row) = self.locate(
            text,
            width,
            self.offset.map_or(Position::Row(scroll), Position::Byte),
        )?;
        let start = visible_start(scroll, index, height);
        let column = row.column(self.offset.unwrap_or(row.start));
        Some((start, column, index - start))
    }

    pub(super) fn has_position(&self) -> bool {
        self.offset.is_some()
    }

    pub(super) fn step(
        &mut self,
        text: &str,
        width: usize,
        height: usize,
        scroll: &mut usize,
        motion: Motion,
    ) {
        let Some((index, current)) = self.locate(
            text,
            width,
            self.offset.map_or(Position::Row(*scroll), Position::Byte),
        ) else {
            return;
        };
        let offset = self.offset.unwrap_or_else(|| current.at_column(0));
        let mut start = visible_start(*scroll, index, height);
        let (new_offset, new_index) = if let Some(target) = motion.row_from(index, height) {
            let mut layout =
                rows::indexed_rows(&self.index, text, width, Position::Row(target)).peekable();
            let mut destination = (index, current);
            while let Some(row) = layout.next_if(|(i, _)| *i <= target) {
                destination = row;
            }
            let (target_index, row) = destination;
            let column = match self.preferred_column {
                Some((previous_width, column)) if previous_width == width => column,
                _ => current.column(offset),
            };
            self.preferred_column = Some((width, column));
            if motion.pages() {
                let next_start = target_index.saturating_sub(index - start);
                // Stop scrolling at the last full viewport even when the cursor can still move down.
                let remaining = layout.take(height.saturating_sub(1)).count();
                start = next_start
                    .min((target_index + remaining).saturating_sub(height.saturating_sub(1)));
            }
            (row.at_column(column), target_index)
        } else {
            self.preferred_column = None;
            let byte = adjacent(text, offset, motion, width).unwrap_or(offset);
            let index = if byte < current.start {
                // A soft wrap has a visible predecessor. A dedented line may have only hidden spaces.
                let indent = self.index.borrow().indent;
                if indent > 0
                    && self
                        .locate(text, width, Position::Row(index.saturating_sub(1)))
                        .is_some_and(|(_, row)| byte >= row.start + row.text.len())
                {
                    return;
                }
                index.saturating_sub(1)
            } else if byte != offset && byte >= current.start + current.text.len() {
                index + 1
            } else {
                index
            };
            (byte, index)
        };
        self.offset = Some(new_offset);
        *scroll = visible_start(start, new_index, height);
    }
}

fn visible_start(scroll: usize, row: usize, height: usize) -> usize {
    scroll.clamp(row.saturating_sub(height.saturating_sub(1)), row)
}

fn adjacent(text: &str, offset: usize, motion: Motion, width: usize) -> Option<usize> {
    // A soft wrap is traversable. A line ending bounds horizontal movement.
    let in_line = |(_, g): &(usize, &str)| !matches!(*g, "\r\n" | "\n");
    let visible = |(_, g): &(usize, &str)| rows::glyph(g, width).1 != 0;
    if matches!(motion, Motion::Left) {
        text[..offset]
            .grapheme_indices(true)
            .rev()
            .take_while(in_line)
            .find(visible)
            .map(|(i, _)| i)
    } else {
        text[offset..]
            .grapheme_indices(true)
            .take_while(in_line)
            .skip(1)
            .find(visible)
            .map(|(i, _)| offset + i)
    }
}

#[cfg(test)]
mod tests {
    use super::{Motion, ReadingCursor};

    #[test]
    fn follows_visual_rows_and_recovers_the_column_after_short_rows() {
        let text = "abcdefg\n\n123";
        let mut cursor = ReadingCursor::default();
        let mut scroll = 0;
        for (motion, expected) in [
            (Motion::Right, Some(1)),
            (Motion::Right, Some(2)),
            (Motion::Down, Some(5)),  // f, on the second row of the same line
            (Motion::Down, Some(6)),  // g, on a one-character row
            (Motion::Down, Some(8)),  // empty source line
            (Motion::Down, Some(11)), // 3, back at the preferred column
            (Motion::Up, Some(8)),
            (Motion::Up, Some(6)),
            (Motion::Up, Some(5)),
        ] {
            cursor.step(text, 3, 2, &mut scroll, motion);
            assert_eq!(cursor.offset, expected);
        }
        assert_eq!(scroll, 1);
        // Widening the pane reflows f onto the first row without moving the cursor.
        assert_eq!(cursor.view(text, 6, 2, scroll), Some((0, 5, 0)));
    }

    #[test]
    fn page_motions_scroll_and_clamp_to_the_last_full_viewport() {
        let text = "0123456789";
        let mut cursor = ReadingCursor::default();
        let mut scroll = 0;
        for (motion, offset, top) in [
            (Motion::HalfDown, 2, 2),
            (Motion::PageDown, 6, 6),
            (Motion::PageDown, 9, 6),
            (Motion::HalfDown, 9, 6),
            (Motion::HalfUp, 7, 4),
            (Motion::PageUp, 3, 0),
            (Motion::PageUp, 0, 0),
        ] {
            cursor.step(text, 1, 4, &mut scroll, motion);
            assert_eq!((cursor.offset, scroll), (Some(offset), top));
        }
        let mut cursor = ReadingCursor::default();
        cursor.step(text, 1, 1, &mut scroll, Motion::HalfDown);
        assert_eq!((cursor.offset, scroll), (Some(1), 1));
    }

    #[test]
    fn after_a_resize_vertical_moves_start_at_the_reflowed_column() {
        let text = "abcdefghijklmnopqrstuvwx";
        let mut cursor = ReadingCursor::default();
        let mut scroll = 0;
        for _ in 0..5 {
            cursor.step(text, 8, 3, &mut scroll, Motion::Right);
        }
        cursor.step(text, 8, 3, &mut scroll, Motion::Down);
        assert_eq!(cursor.offset, Some(13));
        assert_eq!(cursor.view(text, 4, 3, scroll), Some((1, 1, 2)));
        cursor.step(text, 4, 3, &mut scroll, Motion::Down);
        assert_eq!(cursor.offset, Some(17));
    }

    #[test]
    fn first_motion_starts_on_the_first_visible_grapheme() {
        let text = "\u{200b}AB";
        let mut restored = ReadingCursor::default();
        restored.seek_row(text, 4, 0);
        for mut cursor in [ReadingCursor::default(), restored] {
            let mut scroll = 0;
            cursor.step(text, 4, 2, &mut scroll, Motion::Right);
            assert_eq!(cursor.view(text, 4, 2, scroll), Some((0, 1, 0)));
        }
    }

    #[test]
    fn moves_over_displayed_graphemes_and_respects_hard_line_boundaries() {
        let text = "\t\u{301}界e\u{301}\x1b\r\nz";
        let mut cursor = ReadingCursor::default();
        let mut scroll = 0;
        let ideograph = text.find('界').expect("wide character");
        let accent = text.find('e').expect("combined character");
        let control = text.find('\x1b').expect("control character");
        for (motion, offset) in [
            (Motion::Left, 0),
            (Motion::Right, ideograph),
            (Motion::Right, accent),
            (Motion::Right, control),
            (Motion::Right, control),
            (Motion::Left, accent),
            (Motion::Left, ideograph),
            (Motion::Left, 0),
        ] {
            cursor.step(text, 2, 2, &mut scroll, motion);
            assert_eq!(cursor.offset, Some(offset));
        }
        cursor.step("", 2, 2, &mut scroll, Motion::Down);
        assert_eq!(ReadingCursor::default().view("", 2, 2, 0), None);
        assert_eq!(cursor.view(text, 0, 2, scroll), None);
    }
}
