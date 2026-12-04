use ardent_format_guest::tag_child_types::{self, ChildType};
use ardent_format_guest::tag_layouts::{Guest, Layout};
use tree_sitter::Node;

use super::Component;

const CHILDREN: [&str; 4] = ["generic-params", "params", "where", "body"];

impl tag_child_types::Guest for Component {
    fn child_types() -> Vec<ChildType> {
        CHILDREN
            .into_iter()
            .map(|child| ChildType {
                parent: "fn".into(),
                child: child.into(),
                tag: child.into(),
            })
            .collect()
    }
}

impl Guest for Component {
    fn layouts() -> Vec<Layout> {
        let mut layouts = vec![Layout {
            tag: "fn".into(),
            children: CHILDREN.into_iter().map(String::from).collect(),
            allow_custom_children: false,
            allow_custom_properties: false,
            show_when_empty: None,
            empty_spelling: None,
        }];
        for (tag, empty_spelling) in CHILDREN.into_iter().zip(["<>", "()", "where", "{}"]) {
            layouts.push(Layout {
                tag: tag.into(),
                children: Vec::new(),
                allow_custom_children: false,
                allow_custom_properties: false,
                show_when_empty: Some(false),
                empty_spelling: Some(empty_spelling.into()),
            });
        }
        layouts
    }
}

pub(super) fn child_positions(kind: &str, function: Node<'_>) -> Vec<(&'static str, usize)> {
    if kind != "fn" {
        return Vec::new();
    }
    let Some(parameters) = function.child_by_field_name("parameters") else {
        return Vec::new();
    };
    let end_of_return = function
        .child_by_field_name("return_type")
        .unwrap_or(parameters)
        .end_byte();
    // For a bodyless signature the natural position for a body is immediately before the semicolon.
    let before_semicolon = function.end_byte().saturating_sub(1);
    let offsets = [
        parameters.start_byte(),
        parameters.start_byte(),
        end_of_return,
        before_semicolon,
    ];
    CHILDREN.into_iter().zip(offsets).collect()
}
