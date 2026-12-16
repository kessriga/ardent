use super::{Component, actions};
use ardent_format_guest::relocation::{Boundary, Guest, Receipt, Selection};

#[cfg(target_arch = "wasm32")]
ardent_format_guest::relocation::export!(Component with_types_in ardent_format_guest::relocation);

impl Guest for Component {
    fn receipts() -> Vec<Receipt> {
        ["file", "heading"]
            .into_iter()
            .map(|name| Receipt {
                parent: name.into(),
                children: vec!["heading".into()],
            })
            .collect()
    }

    fn select(source: Vec<u8>, node: u32) -> Result<Option<Selection>, String> {
        let nodes = actions::scan(&source)?;
        let Some(section) = nodes.get(node as usize).filter(|n| n.kind == "heading") else {
            return Ok(None);
        };
        let start = section.span.start;
        if start > 0 && source[start as usize - 1] != b'\n' {
            return Ok(None);
        }
        Ok(Some(Selection {
            start,
            end: section.span.end,
            structural: true,
            semantic: None,
        }))
    }

    fn insert(
        source: Vec<u8>,
        parent: Option<u32>,
        payload: Vec<u8>,
    ) -> Result<Option<Boundary>, String> {
        let nodes = actions::scan(&source)?;
        let offset = if let Some(index) = parent {
            let Some(section) = nodes.get(index as usize).filter(|n| n.kind == "heading") else {
                return Ok(None);
            };
            section.span.end as usize
        } else {
            source.len()
        };
        let eol = if source.windows(2).any(|s| s == b"\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let prefix = if offset == 0 || source[..offset].ends_with(b"\n") {
            ""
        } else {
            eol
        };
        let suffix = if offset == source.len() || payload.ends_with(b"\n") {
            ""
        } else {
            eol
        };
        let mut prefix = prefix.to_owned();
        loop {
            let candidate = [
                &source[..offset],
                prefix.as_bytes(),
                &payload,
                suffix.as_bytes(),
                &source[offset..],
            ]
            .concat();
            let start = offset + prefix.len();
            let end = start + payload.len() + suffix.len();
            if actions::scan(&candidate)?.iter().any(|node| {
                node.span.start as usize == start
                    && node.kind == "heading"
                    && node.parent == parent
                    && node.span.end as usize <= end
            }) {
                return Ok(Some(Boundary {
                    offset: offset as u32,
                    prefix,
                    suffix: suffix.into(),
                }));
            }
            // A setext heading otherwise absorbs the preceding paragraph.
            if offset == 0
                || candidate[..start].ends_with(b"\n\n")
                || candidate[..start].ends_with(b"\n\r\n")
            {
                return Ok(None);
            }
            prefix.push_str(eol);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves_the_whole_written_section_only_under_its_intended_parent() -> Result<(), String> {
        let source = b"# Guide\n## Usage\nText\n### Examples\n## Next\n";
        let section = Component::select(source.to_vec(), 1)?.ok_or("missing section")?;
        let payload = &source[section.start as usize..section.end as usize];
        assert_eq!(payload, b"## Usage\nText\n### Examples\n");
        assert!(Component::select(source.to_vec(), 2)?.is_none());
        assert!(Component::insert(b"# Manual\n".to_vec(), Some(0), payload.to_vec())?.is_some());
        assert!(Component::insert(b"## Manual\n".to_vec(), Some(0), payload.to_vec())?.is_none());
        assert!(
            Component::insert(
                b"# Guide\n# Other\n".to_vec(),
                Some(0),
                b"## Usage".to_vec()
            )?
            .is_some_and(|b| b.suffix == "\n" && b.offset == 8)
        );
        assert!(
            Component::insert(b"# A\n## B\n# C\n".to_vec(), Some(0), b"### D\n".to_vec())?
                .is_none()
        );
        Ok(())
    }
    #[test]
    fn separates_setext_headings_from_a_preceding_paragraph() -> Result<(), String> {
        for (ending, expected) in [("", "\n\n"), ("\n", "\n"), ("\n\n", ""), ("\r\n", "\r\n")] {
            let source = format!("# Manual\nDescription{ending}");
            let boundary =
                Component::insert(source.into_bytes(), Some(0), b"Usage\n-----\n".to_vec())?
                    .ok_or("missing setext boundary")?;
            assert_eq!(boundary.prefix, expected);
        }
        Ok(())
    }

    #[test]
    fn preserves_front_matter_and_line_endings() -> Result<(), String> {
        let source = b"---\r\ntitle: Guide\r\n---\r\n# Manual";
        let boundary = Component::insert(source.to_vec(), None, b"# Usage\n".to_vec())?
            .ok_or("missing boundary")?;
        assert_eq!(boundary.offset as usize, source.len());
        assert_eq!(boundary.prefix, "\r\n");
        assert!(boundary.suffix.is_empty());
        Ok(())
    }
}
