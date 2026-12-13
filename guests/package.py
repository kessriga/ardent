"""Package the release components from a wasm32-wasip2 build directory."""

import argparse
import json
import shutil
import tempfile
from contextlib import ExitStack
from functools import partial
from pathlib import Path

from wasmtime import Engine, Store, WasiConfig
from wasmtime.component import Component, Linker


def describe(engine, linker, component_bytes, kind):
    if kind == "value":
        interface_name, function_name = "ardent:value/provider@0.1.0", "describe"
    elif kind == "view":
        interface_name, function_name = "ardent:plugin/stored@0.1.0", "info"
    else:
        interface_name, function_name = "ardent:format/scanner@0.1.0", "describe"
    store = Store(engine)
    store.set_wasi(WasiConfig())
    component = Component(engine, component_bytes)
    instance = linker.instantiate(store, component)
    interface = instance.get_export_index(store, interface_name)
    if interface is None:
        raise ValueError(f"component has no {interface_name} export")
    index = instance.get_export_index(store, function_name, interface)
    if index is None or (function := instance.get_func(store, index)) is None:
        raise ValueError(f"{interface_name} has no {function_name} function")
    metadata = function(store)
    function.post_return(store)
    return metadata


def append_mapping(lines, mapping, indent=0):
    for name, value in mapping.items():
        key = json.dumps(name) if indent else name
        prefix = f"{' ' * indent}{key}:"
        if isinstance(value, dict) and value:
            lines.append(prefix)
            append_mapping(lines, value, indent + 2)
        else:
            lines.append(f"{prefix} {json.dumps(value)}")


def manifest(metadata, kind, declarations):
    lines = [
        "schema: 1",
        f"name: {json.dumps(metadata.name)}",
        f"version: {json.dumps(metadata.version)}",
        f"kind: {kind}",
        f"component: {kind}.wasm",
    ]
    append_mapping(lines, declarations)
    if kind == "format" and metadata.files:
        lines.append("files:")
        lines.extend(f"  - {json.dumps(pattern)}" for pattern in metadata.files)
    if kind == "format" and metadata.prefixes:
        lines.append("prefixes:")
        for prefix in metadata.prefixes:
            key = json.dumps(prefix.name)
            lines.append(f"  {key}:" if prefix.files else f"  {key}: []")
            lines.extend(f"    - {json.dumps(pattern)}" for pattern in prefix.files)
    return "\n".join(lines) + "\n"


def package_fields(pairs):
    fields = {}
    for key, value in pairs:
        if key in fields:
            raise ValueError(f"duplicate package field {key!r}")
        fields[key] = value
    return fields


def reject_interaction(*args):
    raise ValueError("command interaction is unavailable during package inspection")


def stage_packages(build_directory, staging):
    engine = Engine()
    linker = Linker(engine)
    linker.add_wasip2()
    values = Linker(engine)
    values.add_wasip2()
    with values.root() as root:
        for name in ("prompt", "show-result", "confirm", "review-edit"):
            root.add_func(name, reject_interaction)
    packages = []
    for path in Path(__file__).resolve().parent.glob("*/package.json"):
        declarations = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=package_fields)
        kind = declarations.pop("kind")
        if kind not in {"format", "view", "value"}:
            raise ValueError(f"{path}: unknown package kind {kind!r}")
        allowed = {"namespace", "tags", "writable_fields"} if kind == "view" else {"namespace", "list-items", "tags", "language-server"}
        if kind == "value":
            allowed = set()
        allowed.add("dependencies")
        if extra := declarations.keys() - allowed:
            raise ValueError(f"{path}: unknown package fields: {', '.join(sorted(extra))}")
        packages.append((kind, path, declarations))
    for kind, path, declarations in sorted(packages):
        name = path.parent.name
        artifact = f"ardent_{name.replace('-', '_')}_component.wasm"
        component_bytes = (build_directory / artifact).read_bytes()
        metadata = describe(engine, values if kind == "value" else linker, component_bytes, kind)
        if metadata.name != name:
            raise ValueError(f"{name} component declared its name as {metadata.name!r}")
        directory = staging / name
        directory.mkdir(parents=True, exist_ok=True)
        readme = path.with_name("README.md")
        if readme.exists():
            shutil.copyfile(readme, directory / "README.md")
        (directory / f"{kind}.wasm").write_bytes(component_bytes)
        (directory / "plugin.yaml").write_text(manifest(metadata, kind, declarations), encoding="utf-8")


def install(staging, destination, backups):
    with ExitStack() as rollback:
        for directory in staging.iterdir():
            installed = destination / directory.name
            if not installed.exists():
                installed.mkdir()
                rollback.callback(installed.rmdir)
            for source in directory.iterdir():
                target = installed / source.name
                if target.exists() or target.is_symlink():
                    backup = backups / f"{directory.name}-{source.name}"
                    shutil.copy2(target, backup, follow_symlinks=False)
                    undo = partial(backup.replace, target)
                else:
                    undo = target.unlink
                source.replace(target)
                rollback.callback(undo)
        rollback.pop_all()


def package(build_directory, destination):
    new_release = not destination.exists()
    parent = destination.parent if new_release else destination
    parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=parent) as temporary:
        staging = Path(temporary) / "packages"
        stage_packages(build_directory, staging)
        if new_release:
            staging.rename(destination)
        else:
            install(staging, destination, Path(temporary))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build_directory", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    package(args.build_directory, args.destination)
