use std::io;

use serde_json::{Value, json};

use super::ranges::ReplyRanges;
use super::replies::TextEdit;
use super::{Documents, Rename, SourceReplacement, WorkspaceSnapshot, advertised, error};

impl Rename {
    pub(super) fn reference_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        docs: &mut Documents,
        mut target: Value,
        name: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<SourceReplacement>> {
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
                if declaration.old.as_bytes() != identifier {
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
        let mut scope = ranges.resolve(locations, |file| snapshot.source(file), active)?;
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
        Ok(scope)
    }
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
