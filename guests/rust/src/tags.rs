use ardent_format_guest::tags::{self, Declaration, Group, Guest, Value, ValueType};

use super::{Component, ENGINE, properties};

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        let visibility = ("visibility", ValueType::Text, true);
        let ty = ("declared-type", ValueType::Text, true);
        let bound = ("bound", ValueType::Text, true);
        let mut declarations = Vec::new();
        for kind in ["fn", "mod", "struct", "union", "enum", "trait"] {
            declarations.push(tags::declaration(kind, &[visibility]));
        }
        for kind in ["field", "static", "const", "type"] {
            declarations.push(tags::declaration(kind, &[visibility, ty]));
        }
        for kind in ["impl", "macro", "extern", "variant"] {
            declarations.push(tags::declaration(kind, &[]));
        }
        declarations.extend([
            tags::declaration("parameter", &[ty]),
            tags::declaration("return", &[ty]),
            tags::declaration("generic", &[ty, bound]),
        ]);
        declarations
    }

    fn values(source: Vec<u8>) -> Result<Vec<Group>, String> {
        ENGINE.with(|engine| {
            let engine = engine.as_ref().map_err(ToString::to_string)?;
            engine
                .collect(&source, |index, kind, syntax, _| {
                    let values = properties::read(kind, syntax, &source);
                    if values.is_empty() {
                        return None;
                    }
                    let fields = values
                        .into_iter()
                        .map(|p| tags::field(kind, &p.name, Value::Text(p.value)))
                        .collect();
                    Some(Group {
                        node: index,
                        tag: kind.into(),
                        fields,
                    })
                })
                .map_err(|error| error.to_string())
        })
    }
}
