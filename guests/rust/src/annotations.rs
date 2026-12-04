use ardent_format_guest::LeadingSyntax;
use tree_sitter::Node;

pub(super) fn leading<'tree>(kind: &str, node: Node<'tree>) -> LeadingSyntax<'tree> {
    let mut leading = LeadingSyntax {
        start: node.start_byte(),
        children: Vec::new(),
    };
    if matches!(
        kind,
        "attribute"
            | "doc-comment"
            | "body"
            | "where"
            | "where-predicate"
            | "params"
            | "generic-params"
    ) {
        return leading;
    }
    let Some(parent) = node.parent() else {
        return leading;
    };
    let tuple_field = kind == "field" && parent.kind() == "ordered_field_declaration_list";
    let mut cursor = parent.walk();
    if cursor
        .goto_first_child_for_byte(node.start_byte())
        .is_none()
    {
        return leading;
    }
    while cursor.goto_previous_sibling() {
        let previous = cursor.node();
        let kind = match previous.kind() {
            "attribute_item" => "attribute",
            "line_comment" | "block_comment" if previous.child_by_field_name("outer").is_some() => {
                "doc-comment"
            }
            "line_comment" | "block_comment" if previous.child_by_field_name("inner").is_none() => {
                continue;
            }
            "visibility_modifier" if tuple_field => {
                leading.start = previous.start_byte();
                continue;
            }
            _ => break,
        };
        leading.children.push((kind, previous));
        leading.start = previous.start_byte();
    }
    leading.children.reverse();
    leading
}
