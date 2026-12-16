#[cfg(not(feature = "interactive-test"))]
wit_bindgen::generate!({
    path: "../../../wit/value",
    world: "datetime-plugin",
    pub_export_macro: true,
});

#[cfg(feature = "interactive-test")]
wit_bindgen::generate!({
    path: "../../../wit/value",
    world: "interactive-plugin",
    pub_export_macro: true,
});
