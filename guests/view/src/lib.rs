//! Bindings for a stored view component that exports inline properties.

wit_bindgen::generate!({
    path: "../../wit/view",
    world: "stored-view-properties",
    pub_export_macro: true,
});

pub mod editable {
    wit_bindgen::generate!({
        path: "../../wit/view",
        world: "stored-property-editor",
        with: {
            "ardent:plugin/types@0.1.0": crate::ardent::plugin::types,
            "ardent:plugin/inline-properties@0.1.0": crate::exports::ardent::plugin::inline_properties,
        },
        pub_export_macro: true,
    });
}
