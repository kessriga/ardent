use std::{collections::BTreeMap, io, path::Path};

use ardent_core::actions::ReviewedMove;
use ardent_core::highlight::Category;
use ardent_format::RenameAdjustment;

use serde_json::{Value, json};

use super::ranges::ReplyRanges;
use super::replies::TextEdit;
use super::{
    Documents, Rename, SourceReplacement, WorkspaceScope, WorkspaceSnapshot, advertised, error,
};

impl Rename {
    pub(super) fn reference_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        docs: &mut Documents,
        mut target: Value,
        name: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceScope> {
        let bytes = snapshot.source(&self.file)?;
        let identifier = bytes
            .get(self.identifier.clone())
            .ok_or_else(|| error("Invalid selected identifier range"))?;
        let mut declaration = SourceReplacement {
            file: self.file.clone(),
            range: self.identifier.clone(),
            old: std::str::from_utf8(identifier)
                .map_err(io::Error::other)?
                .into(),
            new: name.into(),
        };
        let ranges = ReplyRanges::new(&self.server.root, docs.session.encoding)?;
        let moves = self.module_moves(snapshot, docs, &target, &ranges, &declaration, active)?;
        // An implementation's references can omit its trait declaration and sibling implementations.
        if advertised(&docs.session.capabilities["declarationProvider"]) {
            let reply = docs
                .session
                .request("textDocument/declaration", target.clone(), active)?;
            if let Some((uri, range)) = declaration_location(&reply)? {
                declaration = ranges.one(
                    snapshot,
                    TextEdit {
                        uri,
                        range,
                        new_text: name,
                    },
                    active,
                )?;
                let actual = declaration.old.as_bytes();
                let same = actual == identifier
                    || (self.server.language == "rust"
                        && rust_spelling(actual) == rust_spelling(identifier));
                if !same {
                    return Err(error("Declaration does not identify the selected name"));
                }
                target = json!({"textDocument":{"uri":uri}, "position":range["start"]});
            }
        }
        target["context"] = json!({"includeDeclaration":true});
        let reply = docs
            .session
            .request("textDocument/references", target, active)?;
        let locations = reply
            .as_array()
            .ok_or_else(|| error("No resolved references for rename"))?
            .iter()
            .map(|location| {
                let uri = location["uri"]
                    .as_str()
                    .ok_or_else(|| error("Invalid reference URI"))?;
                Ok(TextEdit {
                    uri,
                    range: &location["range"],
                    new_text: name,
                })
            });
        let mut plugin = self.plugin.clone();
        let mut scope = ranges.resolve_with(
            locations,
            |file| snapshot.source(file),
            active,
            |text, edits| {
                if self.server.language == "rust"
                    && let Some(bare) = name.strip_prefix("r#")
                {
                    // Rust format strings spell implicit captures without the raw identifier prefix.
                    let spans = plugin
                        .highlight(text.as_bytes())
                        .map_err(io::Error::other)?;
                    for edit in edits.iter_mut() {
                        let index =
                            spans.partition_point(|span| span.range.end <= edit.range.start);
                        if spans.get(index).is_some_and(|span| {
                            span.category == Category::StringLiteral
                                && span.range.start <= edit.range.start
                                && edit.range.end <= span.range.end
                        }) {
                            edit.new = bare.to_owned();
                        }
                    }
                }
                let adjustments = plugin
                    .rename_shorthands(text.as_bytes(), &self.declaration_type, name)
                    .map_err(io::Error::other)?;
                for edit in edits {
                    let Some(adjustment) = adjustments.get(&(edit.range.start, edit.range.end))
                    else {
                        continue;
                    };
                    let (range, new) = match adjustment {
                        RenameAdjustment::InsertField(offset) => {
                            (*offset..*offset, format!("{name}: "))
                        }
                        RenameAdjustment::InsertValue(offset) => {
                            (*offset..*offset, format!(": {name}"))
                        }
                        RenameAdjustment::Remove(range) => (range.clone(), String::new()),
                    };
                    edit.old = text
                        .get(range.clone())
                        .ok_or_else(|| error("Invalid shorthand range"))?
                        .to_owned();
                    edit.range = range;
                    edit.new = new;
                }
                Ok(())
            },
        )?;
        if !scope
            .iter()
            .any(|r| r.file == declaration.file && r.range == declaration.range)
        {
            scope.push(declaration);
        }
        // A distinct declaration must independently link back to the exact selected implementation.
        if !scope
            .iter()
            .any(|r| r.file == self.file && r.range == self.identifier)
        {
            return Err(error(
                "The declaration does not reference the selected identifier",
            ));
        }
        if self.server.language == "rust"
            && self.declaration_type.strip_prefix(&self.plugin.namespace) == Some(".parameter")
        {
            self.check_parameter(docs, snapshot, name, &scope, active)?;
        }
        Ok(WorkspaceScope {
            transfer: Default::default(),
            semantic_digest: None,
            notes: vec![],
            replacements: scope,
            moves,
        })
    }
    /// A module's definition locates its source independently of the server's proposed workspace edit.
    fn module_moves(
        &self,
        snapshot: &WorkspaceSnapshot,
        docs: &mut Documents,
        target: &Value,
        ranges: &ReplyRanges,
        declaration: &SourceReplacement,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<ReviewedMove>> {
        if self.server.language != "rust"
            || self.declaration_type.strip_prefix(&self.plugin.namespace) != Some(".mod")
            || !advertised(&docs.session.capabilities["definitionProvider"])
        {
            return Ok(Vec::new());
        }
        let locations = docs
            .session
            .request("textDocument/definition", target.clone(), active)?;
        let Some((uri, _)) = declaration_location(&locations)? else {
            return Ok(Vec::new());
        };
        let definition = ranges.file(uri)?;
        if definition == self.file {
            return Ok(Vec::new());
        }
        let old = declaration.old.as_str();
        let new = declaration.new.as_str();
        let old = old.strip_prefix("r#").unwrap_or(old);
        let new = new.strip_prefix("r#").unwrap_or(new);
        if Path::new(new).file_name().is_none_or(|part| part != new) {
            return Err(error("Invalid module name"));
        }
        if !snapshot.files().contains_key(&definition) {
            return Err(error(format!(
                "{definition} is outside the project's source scope"
            )));
        }
        let def = Path::new(&definition);
        let stem = def.with_extension("");
        let mut moves = Vec::new();
        let directory = if def.file_name().is_some_and(|p| p == "mod.rs") {
            def.parent()
                .ok_or_else(|| error("Invalid module definition"))?
        } else if def.extension().is_some_and(|p| p == "rs")
            && stem.file_name().is_some_and(|p| p == old)
        {
            moves.push(reviewed_move(
                def,
                &def.with_file_name(format!("{new}.rs")),
            )?);
            &stem
        } else {
            // A custom #[path] does not authorize moving an unrelated name.
            return Ok(moves);
        };
        if directory.file_name().is_some_and(|p| p == old)
            && (snapshot
                .files()
                .keys()
                .any(|file| Path::new(file).starts_with(directory))
                || self.server.root.join(directory).is_dir())
        {
            moves.push(reviewed_move(directory, &directory.with_file_name(new))?);
        }
        Ok(moves)
    }
}

/// Rust servers may omit an optional raw prefix. Keep the requested spelling only at an
/// independently authorized identifier or shorthand insertion, before constructing the preview.
pub(super) fn preserve_raw_spelling(
    edits: &mut [SourceReplacement],
    scope: &[SourceReplacement],
    raw: &str,
    bare: &str,
) {
    let allowed: BTreeMap<_, _> = scope
        .iter()
        .map(|edit| ((edit.file.as_str(), edit.range.start, edit.range.end), edit))
        .collect();
    let forms = [
        (raw.to_owned(), bare.to_owned()),
        (format!("{raw}: "), format!("{bare}: ")),
        (format!(": {raw}"), format!(": {bare}")),
    ];
    for edit in edits {
        let Some(expected) = allowed.get(&(edit.file.as_str(), edit.range.start, edit.range.end))
        else {
            continue;
        };
        if edit.old == expected.old
            && forms
                .iter()
                .any(|(requested, canonical)| &expected.new == requested && &edit.new == canonical)
        {
            edit.new.clone_from(&expected.new);
        }
    }
}

fn rust_spelling(name: &[u8]) -> &[u8] {
    name.strip_prefix(b"r#").unwrap_or(name)
}

fn reviewed_move(from: &Path, to: &Path) -> io::Result<ReviewedMove> {
    let relative =
        |p: &Path| crate::tracked::source_path(p).ok_or_else(|| error("Invalid module path"));
    Ok(ReviewedMove {
        from: relative(from)?,
        to: relative(to)?,
    })
}

fn declaration_location(reply: &Value) -> io::Result<Option<(&str, &Value)>> {
    let location = match reply {
        Value::Null => return Ok(None),
        Value::Array(values) => match values.as_slice() {
            [] => return Ok(None),
            [only] => only,
            _ => return Err(error("Ambiguous declaration for rename")),
        },
        other => other,
    };
    let (uri, range) = if location.get("targetUri").is_some() {
        (&location["targetUri"], &location["targetSelectionRange"])
    } else {
        (&location["uri"], &location["range"])
    };
    let uri = uri
        .as_str()
        .ok_or_else(|| error("Invalid declaration URI"))?;
    if !range.is_object() {
        return Err(error("Invalid declaration range"));
    }
    Ok(Some((uri, range)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_one_precise_declaration_location_or_link() -> io::Result<()> {
        let name = json!({"start":{"line":1,"character":4},"end":{"line":1,"character":9}});
        let item = json!({"start":{"line":1,"character":0},"end":{"line":5,"character":1}});
        let uri = "file:///trait.rs";
        let location = json!({"uri":uri,"range":name});
        let link = json!({"targetUri":uri,"targetSelectionRange":name,"targetRange":item});
        for reply in [location.clone(), json!([location]), json!([link])] {
            assert_eq!(declaration_location(&reply)?, Some((uri, &name)));
        }
        for reply in [Value::Null, json!([])] {
            assert!(declaration_location(&reply)?.is_none());
        }
        assert!(declaration_location(&json!([location, link])).is_err());
        assert!(declaration_location(&json!([{"targetUri":uri,"targetRange":item}])).is_err());
        Ok(())
    }
}
