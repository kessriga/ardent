//! Resolve the catalog needed by an edit and route its verified writer under the project lock.

use std::io;
use std::path::Path;

use ardent_core::layout;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, PropertyOwner};
use ardent_core::structure::Structure;
use ardent_core::tags::{ReferenceType, TagDefinitions, ValueType};
use ardent_eval::predicates;
use ardent_format::{FormatPlugin, ViewPlugin};

use super::tag_definitions::Catalog;
use super::{Report, TrackedFile, definition_edit, read_structure_text, views};

#[derive(Clone, Copy)]
pub(crate) struct Edit<'a> {
    pub(super) target: &'a EditTarget,
    pub(super) value: &'a str,
    pub(super) active: &'a dyn Fn() -> bool,
}

impl Edit<'_> {
    pub(super) fn catalog(
        self,
        dir: &Path,
        files: &[TrackedFile],
        definitions: &TagDefinitions,
    ) -> Catalog {
        let target = self.target;
        let owner = match target.kind.writer() {
            EditKind::AssignedTags { .. }
            | EditKind::AppendDeclaredTag { .. }
            | EditKind::FixedChoices { .. }
            | EditKind::RenameProperty { .. }
            | EditKind::DeleteProperty { .. }
            | EditKind::AddProperty { .. }
            | EditKind::Declaration {
                field:
                    DeclarationField::TagRules
                    | DeclarationField::TagRequires
                    | DeclarationField::PropertyDefault
                    | DeclarationField::ValueTypeSetting {
                        setting: ReferenceType::TARGET_TAG,
                        ..
                    },
                ..
            }
            | EditKind::LocalDeclaration {
                field:
                    DeclarationField::PropertyDefault
                    | DeclarationField::ValueTypeSetting {
                        setting: ReferenceType::TARGET_TAG,
                        ..
                    },
                ..
            } => return Catalog::All,
            EditKind::UnsetTag { type_tag, .. } => {
                Some(type_tag.clone()).filter(|id| id.contains('.'))
            }
            EditKind::UnsetStored { .. } => self.stored_type(dir, files),
            EditKind::ChildDefault { owner, .. } => Some(owner.clone()),
            // A first visibility override can target a format tag the project has never referenced.
            EditKind::Declaration {
                field: DeclarationField::PropertyShowWhenEmpty,
                ..
            } if target.entry == "property-overrides" => target
                .field
                .rsplit_once('.')
                .map(|(owner, _)| owner.to_owned()),
            EditKind::Declaration {
                field: DeclarationField::TagShowWhenEmpty,
                ..
            } => Some(target.field.clone()),
            _ => None,
        };
        Catalog::Referenced(owner.filter(|id| !definitions.contains_tag(id)))
    }

    fn stored_type(self, dir: &Path, files: &[TrackedFile]) -> Option<String> {
        let file = files.iter().find(|file| file.path == self.target.file)?;
        let (text, _) = read_structure_text(&dir.join(layout::structure_path(&file.path)))?;
        Structure::from_yaml(&text)
            .ok()?
            .outline
            .nodes
            .into_iter()
            .find(|node| node.path == self.target.node)
            .map(|node| node.type_tag)
    }

    fn check_value_provider(self, report: &Report) -> io::Result<()> {
        let key = match &self.target.kind {
            EditKind::RestoreValue { .. } => self.target.field.as_str(),
            EditKind::UnsetValue { declaration, .. } => declaration,
            _ => return Ok(()),
        };
        let kind = match self.target.kind.writer() {
            EditKind::Tag { declaration, .. }
            | EditKind::UnsetTag { declaration, .. }
            | EditKind::TagField { declaration, .. }
            | EditKind::ChildDefault { declaration, .. } => Some(*declaration),
            EditKind::Stored | EditKind::UnsetStored { .. } => report
                .tag_definitions
                .property_definition(key)
                .and_then(|d| d.kind()),
            _ => None,
        };
        if let Some(ValueType::Plugin(id)) = kind {
            report
                .values
                .require_type(id.as_str())
                .map_err(io::Error::other)?;
        }
        Ok(())
    }

    pub(super) fn commit(
        self,
        dir: &Path,
        report: &mut Report,
        formats: &mut [FormatPlugin],
        views: &mut [ViewPlugin],
    ) -> io::Result<()> {
        self.check_value_provider(report)?;
        let check_declaration = |report: &mut Report| {
            if report
                .tag_definitions
                .reference_properties()
                .next()
                .is_some()
            {
                report.reference_targets = views::reference_choices::Targets::read(
                    dir,
                    &report.files,
                    &report.tag_definitions,
                )?;
            }
            if matches!(self.target.kind.writer(), EditKind::TagField { .. }) {
                return Ok(());
            }
            predicates::check_tag_edit(report, self.target, None)
        };
        let Self {
            target,
            value,
            active,
        } = self;
        let format = report
            .tracked_files
            .iter()
            .find(|file| file.path == target.file)
            .and_then(|file| formats.get_mut(file.format));
        match target.kind.writer() {
            EditKind::RenameProperty { .. } | EditKind::DeleteProperty { .. } => {
                check_declaration(report)?;
                views::rename::commit(dir, report, target, value, active)
            }
            EditKind::FixedChoices { .. } => {
                check_declaration(report)?;
                views::choice_edit::commit(dir, report, target, active)
            }
            EditKind::Command { .. }
            | EditKind::UnsetValue { .. }
            | EditKind::RestoreValue { .. }
            | EditKind::Source { .. }
            | EditKind::ReviewedSource { .. }
            | EditKind::ActionEnabled { .. }
            | EditKind::SyncDirectory(_)
            | EditKind::RefreshSource => Err(io::Error::other(
                "Source properties require a source action",
            )),
            EditKind::Stored
            | EditKind::UnsetStored { .. }
            | EditKind::AssignedTags { .. }
            | EditKind::Tag { .. }
            | EditKind::UnsetTag { .. }
            | EditKind::LocalDeclaration { .. }
            | EditKind::AddProperty {
                owner: PropertyOwner::Node { .. },
                ..
            } => views::commit(dir, report, format, views, target, value, active),
            EditKind::ChildDefault { .. }
            | EditKind::TagField { .. }
            | EditKind::Declaration { .. }
            | EditKind::AppendDeclaredTag { .. }
            | EditKind::AddProperty {
                owner: PropertyOwner::Tag(_),
                ..
            } => {
                check_declaration(report)?;
                definition_edit::commit(dir, target, value, active, report)
            }
        }
    }
}
