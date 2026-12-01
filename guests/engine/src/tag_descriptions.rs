wit_bindgen::generate!({ path: "../../wit", world: "source-tag-descriptions", pub_export_macro: true });
pub use exports::ardent::format::tag_descriptions::{Description, Guest};

pub fn description(tag: &str, member: Option<&str>, text: &str) -> Description {
    Description {
        tag: tag.into(),
        member: member.map(String::from),
        text: text.into(),
    }
}
