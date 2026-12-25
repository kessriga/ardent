//! Check storage constraints and action preconditions before publication.
use std::io;
use std::path::Path;

use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{RequiredValueError, TagDefinitions, local};
use ardent_eval::{ResolvedFile, predicates};

use super::views::reference_choices::{self, declaration};
use super::{Report, definition_edit};
use crate::browse::Candidates;

pub(super) struct Declaration<'a> {
    pub dir: &'a Path,
    pub report: &'a Report,
    pub definitions: &'a TagDefinitions,
    pub target: &'a EditTarget,
}

impl Declaration<'_> {
    fn edits_bounds(&self) -> bool {
        matches!(
            self.target.kind.writer(),
            EditKind::Declaration {
                field: field @ DeclarationField::ValueTypeSetting { .. },
                ..
            } if !field.is_reference_target()
        )
    }

    // Re-read detached and orphaned values at the publication boundary on both save paths.
    pub(super) fn check_bounds(&self) -> io::Result<()> {
        if self.edits_bounds() {
            declaration::validate(self.dir, self.report, self.definitions, self.target)?;
        }
        Ok(())
    }

    pub(super) fn check(
        &self,
        draft: &str,
        (original, edited): (&str, &str),
    ) -> io::Result<Option<declaration::Catalog>> {
        let target = self.target;
        if !target.kind.restoring()
            && target.kind.unset_declaration().is_none()
            && (matches!(target.kind.writer(), EditKind::TagField { .. })
                || matches!(target.kind.writer(), EditKind::ChildDefault { .. })
                    && !draft.is_empty())
        {
            let definition = self
                .definitions
                .property_definition(&target.field)
                .ok_or_else(definition_edit::stale)?;
            reference_choices::validate(self.dir, self.report, &definition, draft)?;
        }
        if original == edited {
            return Ok(None);
        }
        let catalog = if self.edits_bounds() {
            None
        } else {
            declaration::validate(self.dir, self.report, self.definitions, target)?
        };
        Ok(catalog)
    }
}

pub(super) fn required_message(path: &str, key: &str, error: &RequiredValueError) -> String {
    format!("{path}: {}: {error}", local::display(key))
}

pub(super) fn check_required(doc: &ResolvedFile, node: usize, key: &str) -> Result<(), String> {
    let receiver = doc.outline.nodes.get(node).ok_or("Missing receiver")?;
    doc.check_required(node, key)
        .map_err(|error| required_message(&receiver.path, key, &error))
}

pub(super) fn check_view(
    dir: &Path,
    report: &Report,
    target: &EditTarget,
    calls: impl Iterator<Item = predicates::Invocation<'static>>,
) -> io::Result<()> {
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing project root"))?;
    let defs = &report.tag_definitions;
    if defs.has_preconditions() {
        let mut candidates = Candidates::new(report);
        let before = candidates.view(root, &target.file)?;
        let mut context = candidates.into_context();
        for call in calls {
            predicates::check(&before, &mut context, &target.node, call)?;
        }
    }
    Ok(())
}
