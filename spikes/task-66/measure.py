"""Run from any directory with python3 spikes/task-66/measure.py."""

import json
import os
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "target/task-66"
HOST = OUT / "workspace"
GUEST = OUT / "guest"
TARGET = "wasm32-wasip2"


def replace(path, before, after):
    source = path.read_text()
    if source.count(before) != 1:
        raise ValueError(f"Expected one {before!r} in {path}. Check the adapter.")
    path.write_text(source.replace(before, after))


def prepare_guest():
    shutil.copytree(ROOT / "guests/computed/src", GUEST, dirs_exist_ok=True)
    for name in ("consolidated", "external"):
        shutil.copyfile(HERE / f"{name}.rs", GUEST / f"{name}.rs")
    # Borrow the core inference methods, with guest types and the guest's overload table.
    rules = ROOT / "crates/ardent-core/src/tags"
    source = (rules / "rules.rs").read_text()
    methods = (rules / "rules/types.rs").read_text()
    fragment = source[
        source.index("fn node_expression") : source.index("fn can_return_boolean")
    ]
    fragment += methods[methods.index("impl<'a> Types") :]
    fragment = fragment.replace(".map_or(Kind::Dyn, kind)", ".unwrap_or(Kind::Dyn)")
    fragment = fragment.replace("Ok(kind(result))", "Ok(result)")
    (GUEST / "inference.rs").write_text(fragment)
    replace(GUEST / "inference.rs", "super::boolean_field", "boolean_field")
    replace(
        GUEST / "inference.rs",
        ".and_then(ValueType::item_type)",
        ".and_then(item_type)",
    )
    lib = GUEST / "lib.rs"
    replace(
        lib,
        "mod inputs;",
        """mod inputs;
#[cfg(not(any(feature = "cel-core", feature = "nodeve")))]
mod consolidated;
#[cfg(any(feature = "cel-core", feature = "nodeve"))]
mod external;""",
    )
    # Every experimental compile receives a category, even when the source spans lines.
    replace(
        lib,
        "let inputs = inputs::analyze_with_functions(&expression, &functions, &env)?;",
        """let (category, expression) = expression.split_once('\\n').ok_or("missing probe category")?;
            let inputs = inputs::analyze_with_functions(expression, &functions, &env, category)?;""",
    )
    replace(lib, "env.compile(&expression)", "env.compile(expression)")
    inputs = GUEST / "inputs.rs"
    replace(
        inputs,
        "env: &Env,\n) -> Result<Inputs",
        "env: &Env, category: &str,\n) -> Result<Inputs",
    )
    replace(
        inputs,
        "    Ok(reads.inputs)",
        """    if reads.inputs.call_error.is_none() {
        #[cfg(not(any(feature = "cel-core", feature = "nodeve")))]
        let checked = super::consolidated::check(&expr.expr, env, functions, category);
        #[cfg(any(feature = "cel-core", feature = "nodeve"))]
        let checked = super::external::check(expression, functions, category);
        reads.inputs.call_error = checked.err();
    }
    Ok(reads.inputs)""",
    )


def prepare_host():
    HOST.mkdir(parents=True, exist_ok=True)
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(ROOT / name, HOST / name)
    for name in ("wit", "examples", "plugins", "guests"):
        if not (HOST / name).exists():
            (HOST / name).symlink_to(ROOT / name, target_is_directory=True)
    for name in (ROOT / "crates").iterdir():
        if name.name in ("ardent-cli", "ardent-format"):
            shutil.copytree(name, HOST / "crates" / name.name, dirs_exist_ok=True)
        elif name.is_dir() and not (HOST / "crates" / name.name).exists():
            (HOST / "crates").mkdir(exist_ok=True)
            (HOST / "crates" / name.name).symlink_to(name, target_is_directory=True)
    runtime = HOST / "crates/ardent-format/src/runtime/computed.rs"
    replace(
        runtime,
        'include_bytes!("computed.wasm"),',
        '&std::fs::read(std::env::var("PROBE_WASM").expect("probe path")).expect("probe bytes"),',
    )
    # Add the header after the host checks the original source length.
    replace(
        runtime,
        "        if expression.len() > EXPRESSION_BYTES {",
        """        self.compile_for_probe("pre", expression, signatures)
    }

    pub fn compile_for_probe(
        &self, category: &str, expression: &str, signatures: &[Signature],
    ) -> Result<Formula, CelError> {
        if expression.len() > EXPRESSION_BYTES {""",
    )
    replace(
        runtime,
        "        let mut remaining = FUEL;",
        """        let framed;
        let expression = if matches!(std::env::var("PROBE_MODE").as_deref(), Ok("shipped" | "control")) {
            expression
        } else {
            framed = format!("{category}\\n{expression}");
            &framed
        };
        let mut remaining = FUEL;""",
    )
    # For candidates the guest does inference. Keep all other CLI declaration checks.
    predicates = HOST / "crates/ardent-cli/src/browse/computed/predicates.rs"
    replace(
        predicates,
        "        rule.validate_types(",
        """
        if matches!(std::env::var("PROBE_MODE").as_deref(), Ok("shipped" | "control")) {
        rule.validate_types(""",
    )
    replace(
        predicates,
        "        let program = programs\n            .program(rule)",
        "        }\n        let program = programs\n            .program(rule)",
    )
    replace(
        predicates,
        ".compile_with_functions(text, &self.signatures)",
        '.compile_for_probe(if rule.action.is_some() { "pre" } else { "inv" }, text, &self.signatures)',
    )
    replace(
        predicates.with_name("inherited.rs"),
        ".compile_with_functions(text, &self.signatures)",
        '.compile_for_probe("required", text, &self.signatures)',
    )
    tests = HOST / "crates/ardent-cli/src/browse/computed_tests"
    shutil.copyfile(HERE / "probe.rs", tests / "probe.rs")
    replace(tests.with_suffix(".rs"), "mod predicates;", "mod predicates;\nmod probe;")


def build():
    yield "shipped", ROOT / "crates/ardent-format/src/runtime/computed.wasm"
    for name in ("control", "consolidated", "cel-core", "nodeve"):
        args = ["cargo", "build", "--release", "--locked", "--target", TARGET]
        if name == "control":
            args += [
                "-p",
                "ardent-computed-component",
                "--manifest-path",
                "guests/Cargo.toml",
            ]
            binary = "ardent_computed_component"
        else:
            args += ["--features", name, "--manifest-path", str(HERE / "Cargo.toml")]
            binary = "cel_probe"
        start = time.monotonic()
        subprocess.run(
            args + ["--target-dir", str(OUT / "build")], cwd=ROOT, check=True
        )
        path = OUT / "build" / f"{name}.wasm"
        shutil.copyfile(OUT / "build" / TARGET / "release" / f"{binary}.wasm", path)
        print(
            f"{name} build {time.monotonic() - start:.2f}s, {path.stat().st_size} bytes",
            flush=True,
        )
        yield name, path


def verify_cases(mode, rows, baseline):
    assert len(rows) == len(baseline) > 0
    by_id = {row["id"]: row for row in rows}
    assert len(by_id) == len(rows)
    for case in ("effect", "syntax"):
        row = by_id[case]
        assert row["declaration_error"] and row["compile_error"] and "full" not in row
    assert "setProperty" in by_id["effect"]["compile_error"]
    for case in ("prop-name", "prop-full-name", "invalid-multi"):
        assert by_id[case]["declaration_error"], (mode, case)
    if mode in ("cel-core", "nodeve"):
        for case in ("only-result", "prop-name", "prop-full-name", "invalid-multi"):
            assert by_id[case]["call_error"] and by_id[case]["declaration_error"], (
                mode,
                case,
            )
    for case in ("bad-property", "bad-required"):
        assert not by_id[case]["declaration_error"], (mode, case)
        if mode not in ("shipped", "control"):
            assert by_id[case]["call_error"], (mode, case)
    assert by_id["valid-multi"]["full"]["value"] == "true"
    assert by_id["multiline-required"]["full"]["value"] == "3"
    assert by_id["child-size"]["full"]["value"] == "3"
    assert by_id["provider"]["full"]["value"] == "true"
    assert by_id["date"]["full"]["value"] == "2028-02-29"
    assert by_id["plugin-checked"]["full"]["value"] == "1"
    assert by_id["guard"]["empty"]["value"] == "true"
    assert by_id["missing"]["empty"]["error"]
    assert by_id["absent"]["full"]["value"] is None
    assert by_id["required-dynamic"]["declaration_error"]
    assert by_id["selector"]["rename_blocked"]
    assert by_id["regex-type"]["empty"]["value"] == "true"
    assert by_id["regex-type"]["full"]["error"]
    assert by_id["list-valid"]["full"]["value"] == "true"
    assert by_id["dynamic"]["reads"]["node"]["properties"] is None
    assert by_id["guard"]["reads"]["node"]["properties"] == ["count", "frequency"]
    assert by_id["selector"]["reads"]["arguments"] == ["property", "value"]
    assert by_id["provider"]["reads"]["node"]["node_id"]
    for ref, row in zip(baseline, rows):
        assert ref["id"] == row["id"]
        assert ref.get("reads") == row.get("reads"), (mode, row["id"], "reads")
        for key in ("empty", "full"):
            left, right = ref.get(key, {}), row.get(key, {})
            assert left.keys() == right.keys() and left.get("value") == right.get(
                "value"
            ), (mode, row["id"], key)


def summarize(results):
    for mode, rows in results.items():
        verify_cases(mode, rows, results["shipped"])
        for stage, fields in (
            ("declaration", ("declaration_error",)),
            ("direct guest", ("compile_error", "call_error")),
        ):
            failures = {r["id"] for r in rows if any(r[field] for field in fields)}
            rejected = [r["id"] for r in rows if r["valid"] and r["id"] in failures]
            missed = [
                r["id"] for r in rows if not r["valid"] and r["id"] not in failures
            ]
            print(
                f"{mode} {stage}: rejected {len(failures)}, missed {missed}, false positives {rejected}"
            )
            assert not rejected, (mode, stage, rejected)
        valid = [r for r in rows if r["valid"]]
        timings = [
            statistics.median(r[key] for r in valid) / 1000
            for key in ("compile_ns", "evaluate_ns")
        ]
        print(f"{mode}: n={len(valid)}, compile/eval us {timings}")


def run(output):
    prepare_guest()
    prepare_host()
    variants = list(build())
    artifacts = subprocess.check_output(
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "ardent-cli",
            "--bin",
            "ardent",
            "--no-run",
            "--target-dir",
            str(OUT / "native"),
            "--message-format=json-render-diagnostics",
        ],
        cwd=HOST,
        text=True,
    )
    (test,) = [
        record["executable"]
        for record in map(json.loads, artifacts.splitlines())
        if record.get("executable") and record["profile"]["test"]
    ]
    results = {}
    for name, wasm in variants:
        env = dict(
            os.environ,
            PROBE_WASM=str(wasm),
            PROBE_MODE=name,
            PROBE_OUT=str(output),
            PROBE_CASES=str(HERE / "cases.json"),
        )
        subprocess.run(
            [test, "computed_tests::probe::compare", "--nocapture"],
            cwd=HOST / "crates/ardent-cli",
            env=env,
            check=True,
        )
        path = output / f"{name}.json"
        rows = json.loads(path.read_text())
        results[name] = rows
        print(name, len(rows), "cases", flush=True)
    summarize(results)
    final = OUT / "results"
    final.mkdir(exist_ok=True)
    for name in results:
        (output / f"{name}.json").replace(final / f"{name}.json")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        run(Path(directory))
