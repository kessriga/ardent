"""Throwaway TASK-38 experiment. Can a warm Rust semantic model check a proposed Move?"""

import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
TARGET = ROOT.parents[1] / "target/move-prototype"
PROGRAM = TARGET / "release/move-prototype"

# Expected projected rustc diagnostic, semantic conflict, and incoming usage count.
CASES = {
    "simple": (None, "", 1),
    "constructor": ("E0603", "private field crate::engine::Token.0", 1),
    "open_constructor": (None, "", 1),
    "update": ("E0451", "private field crate::control::Model.b", 2),
    "open_update": (None, "", 2),
    "private_dependency": ("E0603", "unresolved crate::engine::helper", 1),
    "private_result": ("is private", "private return type", 1),
    "binary_main": ("E0601", "entry point", 0),
    "library_main": (None, "", 0),
    "unused_glob": ("unused import", "", 1),
    "shadow": (None, "dependency rebound", 1),
    "repaired_shadow": (None, "", 1),
}


def compile_crate(folder, expected=None, *, incremental=False):
    binary = (folder / "main.rs").exists()
    source = "main.rs" if binary else "lib.rs"
    kind = "bin" if binary else "lib"
    cache = ["-C", "incremental=cache"] if incremental else []
    start = time.perf_counter()
    result = subprocess.run(
        [
            "rustc",
            "--edition=2024",
            "--emit=metadata",
            "--crate-type",
            kind,
            "-Adead_code",
            "--error-format=short",
            *cache,
            source,
        ],
        cwd=folder,
        check=False,
        capture_output=True,
        text=True,
    )
    elapsed = (time.perf_counter() - start) * 1000
    if expected:
        assert result.returncode == 1 and expected in result.stderr, (
            folder,
            result.stderr,
        )
    else:
        assert result.returncode == 0, (folder, result.stderr)
    return elapsed


def regressions(directory):
    output = subprocess.check_output([PROGRAM, directory], text=True)
    observed = set()
    for line in output.splitlines():
        case, count, reason = line.split("\t")
        diagnostic, conflict, usages = CASES[case]
        compile_crate(directory / case / "before")
        compile_crate(directory / case / "after", diagnostic)
        assert (
            int(count) == usages
            and bool(reason) == bool(conflict)
            and conflict in reason
        ), line
        observed.add(case)
        print(f"{case:20} rustc {diagnostic or 'ok':14} model {reason or 'ok'}")
    assert observed == CASES.keys()
    after = directory / "repaired_shadow/after"
    assert "crate::engine::helper()" in (after / "control.rs").read_text()
    assert "crate::control::moved()" in (after / "other0.rs").read_text()
    assert "fn moved" not in (after / "engine.rs").read_text()


def warm_compiler(folder):
    # Reuse the same source paths and cache, alternating actual edits and undo.
    work = folder / "incremental"
    shutil.copytree(folder / "before", work)
    changed = [
        f.name
        for f in work.glob("*.rs")
        if f.read_bytes() != (folder / "after" / f.name).read_bytes()
    ]
    compile_crate(work, incremental=True)
    times = []
    for _ in range(5):
        for stage in ("after", "before"):
            for name in changed:
                shutil.copyfile(folder / stage / name, work / name)
            elapsed = compile_crate(work, incremental=True)
            if stage == "after":
                times.append(elapsed)
    return statistics.median(times)


def benchmark(directory, modules, callers):
    folder = directory / f"{modules}-{callers}"
    args = [str(PROGRAM), str(modules), str(callers), str(folder)]
    pid = os.spawnv(os.P_NOWAIT, args[0], args)
    _, status, usage = os.wait4(pid, 0)
    assert os.waitstatus_to_exitcode(status) == 0
    peak = usage.ru_maxrss / (1024**2 if sys.platform == "darwin" else 1024)
    compile_crate(folder / "before")
    times = [compile_crate(folder / "after") for _ in range(5)]
    print(
        f"  helper peak {peak:.1f} MiB, rustc metadata median {statistics.median(times):.1f} ms,"
        f" incremental {warm_compiler(folder):.1f} ms",
        flush=True,
    )


if __name__ == "__main__":
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--target-dir", TARGET],
        cwd=ROOT,
        check=True,
    )
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        regressions(directory)
        sys.stdout.flush()
        for size in [(1, 1), (200, 1), (200, 100)]:
            benchmark(directory, *size)
