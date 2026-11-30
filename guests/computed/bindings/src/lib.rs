//! Component bindings shared by the CEL evaluator's exported functions.

pub mod computed {
    wit_bindgen::generate!({
        path: "../../../wit/computed",
        world: "computed",
        pub_export_macro: true,
    });
}
