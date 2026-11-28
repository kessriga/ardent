"""Exercise the install and format recipes in a disposable checkout."""

import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path


REPO = Path(__file__).resolve().parents[1]


class RecipeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        shutil.copy(REPO / "Justfile", self.root)
        self.env = os.environ.copy()
        self.env.pop("CARGO_INSTALL_ROOT", None)

    def just(self, *args):
        subprocess.run(["just", *args], cwd=self.root, env=self.env, check=True)

    def prepare_install(self):
        # Real Cargo resolves install.root. This fixture records the installed binary's arguments.
        self.env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
        self.env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
        self.env["HOME"] = str(self.root)
        self.env["XDG_CONFIG_HOME"] = str(self.root / "user settings")
        calls = self.root / "plugin-calls"
        self.env["PLUGIN_CALLS"] = str(calls)
        crate = self.root / "crates/ardent-cli"
        (crate / "src").mkdir(parents=True)
        (crate / "Cargo.toml").write_text('[package]\nname = "ardent"\nversion = "0.1.0"\nedition = "2024"\n')
        (crate / "src/main.rs").write_text("""
use std::{env, fs::OpenOptions, io::Write};
fn main() {
    let mut log = OpenOptions::new().create(true).append(true)
        .open(env::var_os("PLUGIN_CALLS").unwrap()).unwrap();
    writeln!(log, "{}", env::args().skip(1).collect::<Vec<_>>().join(" ")).unwrap();
}
""")
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=crate, env=self.env, check=True)
        (self.root / ".cargo").mkdir()
        install_root = self.root / "local tools"
        (self.root / ".cargo/config.toml").write_text(f"[install]\nroot = {json.dumps(str(install_root))}\n")
        (self.root / "scripts").mkdir()
        shutil.copy(REPO / "scripts/install.sh", self.root / "scripts")
        for name in ("markdown", "rust"):
            package = self.root / "plugins" / name
            package.mkdir(parents=True)
            (package / "plugin.yaml").write_text("version: 0.1.0")
            (package / "format.wasm").write_bytes(name.encode())
        tools = self.root / "tools"
        tools.mkdir()
        for name in ("python", "python3"):
            launcher = tools / name
            launcher.write_text("#!/bin/sh\nexit 77\n")
            launcher.chmod(0o755)
        self.env["PATH"] = f"{tools}{os.pathsep}{self.env['PATH']}"
        return calls, install_root

    def test_install_refreshes_only_the_bundles_at_cargos_destination(self):
        calls, install_root = self.prepare_install()
        self.just("install")
        packages = install_root / "bin/plugins"
        (packages / "third-party").mkdir()
        (packages / "rust/retired.txt").touch()
        (self.root / "plugins/rust/format.wasm").write_bytes(b"new component")
        self.just("install")
        self.assertEqual(sorted(p.name for p in (packages / "rust").iterdir()), ["format.wasm", "plugin.yaml"])
        self.assertEqual((packages / "rust/format.wasm").read_bytes(), b"new component")
        self.assertTrue((packages / "third-party").is_dir())
        self.just("install", "override")
        self.assertEqual((self.root / "override/bin/plugins/markdown/format.wasm").read_bytes(), b"markdown")
        self.assertEqual(calls.read_text().splitlines(), ["plugin install markdown", "plugin install rust"] * 3)

    def test_occupied_installer_lock_stops_before_cargo_replaces_the_binary(self):
        _, install_root = self.prepare_install()
        lock = self.root / ".ardent-installing"
        lock.mkdir()
        owner = lock / "pid"
        owner.write_text("other installer")
        result = subprocess.run(["just", "install"], cwd=self.root, env=self.env, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(str(lock), result.stderr)
        self.assertIn("move the lock directory aside", result.stderr)
        self.assertFalse((install_root / "bin/ardent").exists())
        self.assertEqual(owner.read_text(), "other installer")

    def test_failed_release_publication_restores_both_bundles(self):
        calls, install_root = self.prepare_install()
        self.just("install")
        for name in ("markdown", "rust"):
            (self.root / f"plugins/{name}/format.wasm").write_bytes(b"new component")
        move = self.root / "tools/mv"
        move.write_text("""#!/bin/sh
case "$1" in */.ardent-installing/rust) exit 1 ;; esac
exec "$REAL_MV" "$@"
""")
        move.chmod(0o755)
        self.env["REAL_MV"] = shutil.which("mv")
        with self.assertRaises(subprocess.CalledProcessError):
            self.just("install")
        for name in ("markdown", "rust"):
            installed = install_root / f"bin/plugins/{name}/format.wasm"
            self.assertEqual(installed.read_bytes(), name.encode())
        self.assertEqual(calls.read_text().splitlines(), ["plugin install markdown", "plugin install rust"])

    def test_piped_installer_builds_and_installs_from_the_downloaded_snapshot(self):
        calls, _ = self.prepare_install()
        archive = self.root / "source.tar.gz"
        with tarfile.open(archive, "w:gz") as snapshot:
            for name in ("crates", "plugins"):
                snapshot.add(self.root / name, arcname=f"ardent-main/{name}")
        # Serve the unpublished snapshot through curl's file transport.
        curl = self.root / "tools/curl"
        curl.write_text("""#!/bin/sh
test "$2" = https://codeload.github.com/kessriga/ardent/tar.gz/refs/heads/main || exit 2
exec "$REAL_CURL" -fsSL "$SNAPSHOT" -o "$4"
""")
        curl.chmod(0o755)
        self.env.update(REAL_CURL=shutil.which("curl"), SNAPSHOT=archive.as_uri())
        self.env["CARGO_INSTALL_ROOT"] = "../installed"
        outside = self.root / "empty"
        outside.mkdir()
        script_url = (self.root / "scripts/install.sh").as_uri()
        subprocess.run(["sh", "-c", '"$REAL_CURL" -fsSL "$1" | sh', "sh", script_url],
                       cwd=outside, env=self.env, check=True)
        self.assertEqual(list(outside.iterdir()), [])
        self.assertEqual(calls.read_text().splitlines(), ["plugin install markdown", "plugin install rust"])
        for name in ("markdown", "rust"):
            component = self.root / f"installed/bin/plugins/{name}/format.wasm"
            self.assertEqual(component.read_bytes(), name.encode())

    def test_fmt_md_preserves_snapshot_inputs(self):
        path = Path("crates/ardent-format/tests/markdown/guide.md")
        fixture = self.root / path
        fixture.parent.mkdir(parents=True)
        original = (REPO / path).read_bytes()
        fixture.write_bytes(original)
        ordinary = self.root / "guide.md"
        ordinary.write_bytes(original)

        self.just("fmt-md", ".")
        self.assertEqual(fixture.read_bytes(), original)
        self.just("fmt-md", str(path))
        self.assertEqual(fixture.read_bytes(), original)
        self.assertNotEqual(ordinary.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
