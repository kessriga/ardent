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
    # Only the experimental variants receive a result category before the first newline.
    replace(
        lib,
        "let inputs = inputs::analyze_with_functions(&expression, &functions, &env)?;",
        """let (category, expression) = expression.split_once('\\n').unwrap_or(("pre", &expression));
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
    inherited = predicates.with_name("inherited.rs")
    replace(
        inherited,
        ".compile_with_functions(text, &self.signatures)",
        """
                        .compile_with_functions(
                            &if matches!(std::env::var("PROBE_MODE").as_deref(), Ok("shipped" | "control")) {
                                text.clone()
                            } else {
                                format!("required\\n{text}")
                            }, &self.signatures)""",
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


def summarize(results):
    baseline = results["shipped"]
    for mode, rows in results.items():
        assert len(rows) == len(baseline) > 0
        by_id = {row["id"]: row for row in rows}
        assert len(by_id) == len(rows)
        assert all("declaration_ns" in row for row in rows)
        assert by_id["effect"]["error"] and "full" not in by_id["effect"]
        assert by_id["provider"]["full"]["value"] == "true"
        assert by_id["date"]["full"]["value"] == "2028-02-29"
        assert by_id["plugin-checked"]["full"]["value"] == "1"
        assert by_id["guard"]["empty"]["value"] == "true"
        assert by_id["missing"]["empty"]["error"]
        assert by_id["absent"]["full"]["value"] is None
        assert by_id["required-dynamic"]["error"]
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
                assert left.get("value") == right.get("value") and (
                    "error" in left
                ) == ("error" in right), (mode, row["id"], key)
        missed = [r["id"] for r in rows if not r["valid"] and not r["error"]]
        rejected = [r["id"] for r in rows if r["valid"] and r["error"]]
        common = [
            r
            for i, r in enumerate(rows)
            if r["valid"] and all(not other[i]["error"] for other in results.values())
        ]
        timings = [
            statistics.median(r[key] for r in common) / 1000
            for key in ("compile_ns", "evaluate_ns")
        ]
        print(
            f"{mode}: missed {missed}, rejected {rejected}, n={len(common)}, compile/eval us {timings}"
        )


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
