//! Bindings for a stored view component that exports inline properties.

wit_bindgen::generate!({
    path: "../../wit/view",
    world: "stored-view-properties",
    pub_export_macro: true,
});
