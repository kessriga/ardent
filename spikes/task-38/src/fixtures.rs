//! Synthetic crates. Every input must compile before moving its selected declaration.
use std::fmt::Write;

pub struct Case {
    pub name: &'static str,
    pub root: &'static str,
    pub engine: &'static str,
    pub control: &'static str,
    pub selected: &'static str,
    pub caller: &'static str,
    pub omit_repair: bool,
}

impl Default for Case {
    fn default() -> Self {
        Self {
            name: "simple",
            root: "",
            engine: "pub fn moved() {}",
            control: "",
            selected: "moved",
            caller: "pub fn caller() { crate::engine::moved(); }",
            omit_repair: false,
        }
    }
}

pub fn cases() -> Vec<Case> {
    let mut cases = vec![Case::default()];
    for (name, engine) in [
        (
            "constructor",
            "pub struct Token(u8); pub fn moved() { let _ = Token(7); }",
        ),
        (
            "open_constructor",
            "pub struct Token(pub(crate) u8); pub fn moved() { let _ = Token(7); }",
        ),
    ] {
        cases.push(Case {
            name,
            engine,
            ..Case::default()
        });
    }
    for (name, engine) in [
        (
            "update",
            "pub struct Model { pub a: u8, b: u8 } pub fn caller(x: Model) { let _ = Model { a: 1, ..x }; }",
        ),
        (
            "open_update",
            "pub struct Model { pub a: u8, pub(crate) b: u8 } pub fn caller(x: Model) { let _ = Model { a: 1, ..x }; }",
        ),
    ] {
        cases.push(Case {
            name,
            engine,
            selected: "Model",
            caller: "",
            ..Case::default()
        });
    }
    cases.extend([
        Case { name: "private_dependency", engine: "fn helper() {} pub fn moved() { helper(); }", ..Case::default() },
        Case { name: "private_result", engine: "struct Token; pub(crate) fn make() -> Token { Token } pub fn moved() { let _ = make(); }", ..Case::default() },
        Case { name: "binary_main", selected: "main", root: "fn main() {}", engine: "", caller: "", ..Case::default() },
        Case { name: "library_main", selected: "main", root: "fn main() {}", engine: "", caller: "", ..Case::default() },
        Case { name: "unused_glob", root: "#![deny(unused_imports)]", caller: "use crate::engine::*; pub fn caller() { moved(); }", ..Case::default() },
    ]);
    for (name, omit_repair) in [("shadow", true), ("repaired_shadow", false)] {
        cases.push(Case {
            name,
            omit_repair,
            engine: "pub(crate) fn helper() -> u8 { 1 } pub fn moved() -> u8 { helper() }",
            control: "fn helper() -> u8 { 2 }",
            ..Case::default()
        });
    }
    cases
}

pub struct File {
    pub path: String,
    pub text: String,
}

impl Case {
    pub fn files(&self, modules: usize, callers: usize) -> Vec<File> {
        let binary = self.name == "binary_main";
        let mut files = vec![
            File {
                path: if binary { "main.rs" } else { "lib.rs" }.into(),
                text: format!("{}\nmod engine;\nmod control;\n", self.root),
            },
            File {
                path: "engine.rs".into(),
                text: format!("{}\n", self.engine),
            },
            File {
                path: "control.rs".into(),
                text: format!("{}\n", self.control),
            },
        ];
        for i in 0..modules {
            writeln!(files[0].text, "mod other{i};").expect("write string");
            let mut text = String::new();
            if i < callers {
                writeln!(text, "{}", self.caller).expect("write string");
            }
            if modules > 1 {
                for j in 0..50 {
                    writeln!(text, "pub fn unrelated{j}(x: u32) -> u32 {{ x + {j} }}")
                        .expect("write string");
                }
            }
            files.push(File {
                path: format!("other{i}.rs"),
                text,
            });
        }
        files
    }
}
