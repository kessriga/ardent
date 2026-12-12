"""Exercise the install and format recipes in a disposable checkout."""

import os
import shutil
import subprocess
import tarfile
import time
import tempfile
import unittest
from pathlib import Path


REPO = Path(__file__).resolve().parents[1]
COMPONENTS = {"markdown": "format.wasm", "rust": "format.wasm", "markdown-task": "view.wasm", "yaml": "format.wasm", "datetime": "value.wasm"}


class RecipeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        shutil.copy(REPO / "Justfile", self.root)
        self.env = os.environ.copy()
        self.env.pop("CARGO_INSTALL_ROOT", None)
        self.env.pop("CARGO_TARGET_DIR", None)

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
use std::{env, fs, fs::OpenOptions, io::Write, path::Path, thread, time::Duration};
fn main() {
    if env::args().nth(1).as_deref() == Some("--identity") {
        println!("{}", include_str!("../identity"));
        return;
    }
    let args: Vec<_> = env::args().skip(1).collect();
    assert_eq!(args, ["plugin", "refresh-bundled"]);
    for (name, file) in [("markdown", "format.wasm"), ("rust", "format.wasm"), ("markdown-task", "view.wasm"), ("yaml", "format.wasm"), ("datetime","value.wasm")] {
        if name == "rust" && let Some(path) = env::var_os("WAIT_FOR_OTHER_USER") {
            let path = Path::new(&path);
            fs::write(path.with_extension("ready"), "").unwrap();
            while !path.exists() {
                thread::sleep(Duration::from_millis(10));
            }
        }
        if let Some(user) = env::var_os("OBSERVED_PACKAGES") {
            let binary = env::current_exe().unwrap();
            let component = binary.parent().unwrap().join("plugins").join(name).join(file);
            fs::copy(component, Path::new(&user).join(name)).unwrap();
        }
    }
    let mut log = OpenOptions::new().create(true).append(true)
        .open(env::var_os("PLUGIN_CALLS").unwrap()).unwrap();
    writeln!(log, "{}", args.join(" ")).unwrap();
}
""")
        (crate / "identity").write_text("first")
        shutil.copytree(REPO / "crates/ardent-cli/install-driver", crate / "install-driver",
                        ignore=shutil.ignore_patterns("target"))
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=crate, env=self.env, check=True)
        (self.root / ".cargo").mkdir()
        install_root = self.root / "local tools"
        (self.root / ".cargo/config.toml").write_text('[install]\nroot = "local tools/"\n')
        (self.root / "scripts").mkdir()
        shutil.copy(REPO / "scripts/install.sh", self.root / "scripts")
        for name, file in COMPONENTS.items():
            package = self.root / "plugins" / name
            package.mkdir(parents=True)
            (package / "plugin.yaml").write_text("version: 0.1.0")
            (package / file).write_bytes(name.encode())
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
        subprocess.run(["sh", "-c", "umask 077 && just install"], cwd=self.root, env=self.env, check=True)
        self.assertEqual((install_root / "bin/.ardent-release.lock").stat().st_mode & 0o777, 0o444)
        packages = install_root / "bin/plugins"
        (packages / "third-party").mkdir()
        (packages / "rust/retired.txt").touch()
        (self.root / "plugins/rust/format.wasm").write_bytes(b"new component")
        self.just("install")
        self.assertEqual(sorted(p.name for p in (packages / "rust").iterdir()), ["format.wasm", "plugin.yaml"])
        self.assertEqual((packages / "rust/format.wasm").read_bytes(), b"new component")
        self.assertTrue((packages / "third-party").is_dir())
        self.just("install", "override")
        for name, file in COMPONENTS.items():
            component = self.root / f"override/bin/plugins/{name}/{file}"
            self.assertEqual(component.read_bytes(), b"new component" if name == "rust" else name.encode())
        self.assertEqual(calls.read_text().splitlines(), ["plugin refresh-bundled"] * 3)
        self.assertFalse((install_root / "bin/ardent-install-driver").exists())

    def test_restrictive_umask_keeps_release_packages_accessible_to_the_bin_directory_audience(self):
        self.prepare_install()
        for mode in (0o755, 0o775, 0o770, 0o700):
            with self.subTest(bin_mode=oct(mode)):
                root = self.root / f"install-{mode:o}"
                bin_dir = root / "bin"
                bin_dir.mkdir(parents=True)
                bin_dir.chmod(mode)
                for umask in (0o077, 0o022, 0o077):
                    subprocess.run(["just", "install", str(root)], cwd=self.root, env=self.env, umask=umask, check=True)
                    self.assertEqual((bin_dir / "ardent").stat().st_mode & 0o055, mode & 0o055)
                    packages = bin_dir / "plugins"
                    self.assertEqual(packages.stat().st_mode & 0o077, mode & 0o077)
                    for name, file in COMPONENTS.items():
                        package = packages / name
                        self.assertEqual(package.stat().st_mode & 0o055, mode & 0o055)
                        self.assertEqual((package / file).stat().st_mode & 0o044, mode & 0o044)

    def test_shared_cargo_root_keeps_tracking_files_writable_for_the_next_installer(self):
        self.prepare_install()
        root = self.root / "shared"
        root.mkdir()
        root.chmod(0o2770)
        subprocess.run(["just", "install", str(root)], cwd=self.root, env=self.env, umask=0o077, check=True)
        self.assertEqual((root / "bin").stat().st_mode & 0o077, 0o070)
        for name in (".crates.toml", ".crates2.json"):
            self.assertEqual((root / name).stat().st_mode & 0o077, 0o060)

    @unittest.skipUnless(os.name == "posix", "requires Unix group ownership")
    def test_shared_root_without_setgid_keeps_its_supplementary_group(self):
        groups = set(os.getgroups()) - {os.getegid()}
        if not groups:
            self.skipTest("account has no supplementary group distinct from its primary group")
        group = min(groups)
        _, root = self.prepare_install()
        root.mkdir()
        os.chown(root, -1, group)
        root.chmod(0o770)
        subprocess.run(["just", "install", str(root)], cwd=self.root, env=self.env, umask=0o077, check=True)
        for name in ("bin", "bin/plugins", "bin/ardent", ".crates.toml", ".crates2.json"):
            with self.subTest(path=name):
                self.assertEqual((root / name).stat().st_gid, group)
        self.assertEqual((root / "bin").stat().st_mode & 0o077, 0o070)
        for name in (".crates.toml", ".crates2.json"):
            tracker = root / name
            self.assertEqual(tracker.stat().st_mode & 0o077, 0o060)
            self.assertIn("ardent 0.1.0", tracker.read_text())
        self.assertEqual(subprocess.check_output([root / "bin/ardent", "--identity"], text=True).strip(), "first")
        for name, file in COMPONENTS.items():
            component = root / "bin/plugins" / name / file
            self.assertEqual(component.stat().st_gid, group)
            self.assertEqual(component.read_bytes(), name.encode())

    def test_existing_probe_is_preserved_and_stale_journal_blocks_binary_replacement(self):
        _, install_root = self.prepare_install()
        binary_dir = install_root / "bin"
        journal = binary_dir / "plugins/.ardent-installing"
        journal.mkdir(parents=True)
        (journal / "prior").touch()
        probe = binary_dir / "ardent-install-driver"
        probe.write_bytes(b"someone else's executable")
        result = subprocess.run(["just", "install"], cwd=self.root, env=self.env, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("plugins/.ardent-installing", result.stderr)
        self.assertFalse((binary_dir / "ardent").exists())
        self.assertTrue((journal / "prior").exists())
        self.assertEqual(probe.read_bytes(), b"someone else's executable")

    @unittest.skipUnless(os.name == "posix", "uses Unix advisory locks")
    def test_two_accounts_share_the_destination_lock_and_refresh_the_current_release(self):
        import fcntl

        _, install_root = self.prepare_install()
        other = self.root / "second-checkout"
        other.mkdir()
        for name in ("crates", "plugins", "scripts"):
            shutil.copytree(self.root / name, other / name, ignore=shutil.ignore_patterns("target"))
        shutil.copy(self.root / "Justfile", other)
        (other / ".cargo").mkdir()
        (other / ".cargo/config.toml").write_text('[install]\nroot = "../local tools/"\n')
        (other / "crates/ardent-cli/identity").write_text("second")
        for name, file in COMPONENTS.items():
            (other / f"plugins/{name}/{file}").write_bytes(b"second")
        home = self.root / "second-account"
        home.mkdir()
        first_packages = self.root / "first-packages"
        second_packages = home / "second-packages"
        first_packages.mkdir()
        second_packages.mkdir()
        signal = self.root / "resume-user"
        bin_dir = install_root / "bin"
        bin_dir.mkdir(parents=True)
        lock = bin_dir / ".ardent-release.lock"
        lock.touch(mode=0o444)
        with lock.open("rb") as held:
            fcntl.flock(held, fcntl.LOCK_EX)
            first = subprocess.Popen(["just", "install"], cwd=self.root,
                                     env=dict(self.env, WAIT_FOR_OTHER_USER=str(signal),
                                              OBSERVED_PACKAGES=str(first_packages)))
            try:
                # The implicit-root driver probe is published before it waits for the release lock.
                self.wait_for(bin_dir / "ardent-install-driver", first)
                self.assertFalse((bin_dir / "ardent").exists())
                # Hold the second probe's diagnostic until the first account has copied Markdown.
                wrapper = other / "tools"
                wrapper.mkdir()
                cargo = wrapper / "cargo"
                cargo.write_text("""#!/bin/sh
case " $* " in
    *" --root "*) exec "$REAL_CARGO" "$@" ;;
    *"/install-driver "*) "$REAL_CARGO" "$@"; result=$?
        touch "$PROBE_FINISHED"
        while [ ! -f "$RELEASE_PROBE" ]; do sleep 0.05; done
        exit "$result" ;;
esac
exec "$REAL_CARGO" "$@"
""")
                cargo.chmod(0o755)
                probed = self.root / "second-probed"
                proceed = self.root / "allow-second"
                second_env = dict(self.env, HOME=str(home), PATH=f"{wrapper}:{self.env['PATH']}",
                                  XDG_CONFIG_HOME=str(home / "user settings"), OBSERVED_PACKAGES=str(second_packages),
                                  REAL_CARGO=shutil.which("cargo"), PROBE_FINISHED=str(probed),
                                  RELEASE_PROBE=str(proceed))
                second = subprocess.Popen(["just", "install"], cwd=other, env=second_env)
                try:
                    self.wait_for(probed, second)
                    fcntl.flock(held, fcntl.LOCK_UN)
                    self.wait_for(signal.with_suffix(".ready"), first)
                    self.assertEqual((first_packages / "markdown").read_bytes(), b"markdown")
                    self.assertFalse((first_packages / "rust").exists())
                    # The destination stays locked for installers while release readers can proceed.
                    installer_fd = os.open(bin_dir, os.O_RDONLY)
                    try:
                        with self.assertRaises(BlockingIOError):
                            fcntl.flock(installer_fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    finally:
                        os.close(installer_fd)
                    fcntl.flock(held, fcntl.LOCK_SH | fcntl.LOCK_NB)
                finally:
                    proceed.touch()
                    fcntl.flock(held, fcntl.LOCK_UN)
                    signal.touch()
                    second.wait(timeout=60)
                self.assertEqual(second.returncode, 0)
            finally:
                fcntl.flock(held, fcntl.LOCK_UN)
                signal.touch()
                first.wait(timeout=60)
        self.assertEqual(first.returncode, 0)
        self.assertFalse((bin_dir / "ardent-install-driver").exists())
        self.assertEqual(subprocess.check_output([bin_dir / "ardent", "--identity"], text=True).strip(), "second")
        for name, file in COMPONENTS.items():
            self.assertEqual((bin_dir / f"plugins/{name}/{file}").read_bytes(), b"second")
            self.assertEqual((first_packages / name).read_bytes(), name.encode())
            self.assertEqual((second_packages / name).read_bytes(), b"second")

    def wait_for(self, path, process):
        deadline = time.monotonic() + 45
        while not path.exists():
            self.assertIsNone(process.poll(), f"installer exited before creating {path}")
            self.assertLess(time.monotonic(), deadline, f"installer never created {path}")
            time.sleep(0.02)

    def test_failed_release_publication_restores_all_bundles(self):
        calls, install_root = self.prepare_install()
        self.just("install")
        for name, file in COMPONENTS.items():
            (self.root / f"plugins/{name}/{file}").write_bytes(b"new component")
        binary = install_root / "bin/ardent"
        previous_binary = binary.read_bytes()
        (self.root / "crates/ardent-cli/identity").write_text("second")
        move = self.root / "tools/mv"
        move.write_text("""#!/bin/sh
case "$1" in */.ardent-installing/rust) exit 1 ;; esac
exec "$REAL_MV" "$@"
""")
        move.chmod(0o755)
        self.env["REAL_MV"] = shutil.which("mv")
        with self.assertRaises(subprocess.CalledProcessError):
            self.just("install")
        self.assertEqual(binary.read_bytes(), previous_binary)
        for name, file in COMPONENTS.items():
            installed = install_root / f"bin/plugins/{name}/{file}"
            self.assertEqual(installed.read_bytes(), name.encode())
        self.assertEqual(calls.read_text().splitlines(), ["plugin refresh-bundled"])

    def test_cargo_failure_after_binary_replacement_restores_a_previous_or_empty_install(self):
        calls, install_root = self.prepare_install()
        self.just("install")
        binary = install_root / "bin/ardent"
        original = binary.read_bytes()
        original_link = self.root / "original-binary"
        os.link(binary, original_link)
        for name, file in COMPONENTS.items():
            (self.root / f"plugins/{name}/{file}").write_bytes(b"replacement")
        cargo = self.root / "tools/cargo"
        cargo.write_text("""#!/bin/sh
case " $* " in
    *" --force --root "*) echo "partial executable" > "$BROKEN_BINARY.new"
        mv "$BROKEN_BINARY.new" "$BROKEN_BINARY"; exit 1 ;;
esac
exec "$REAL_CARGO" "$@"
""")
        cargo.chmod(0o755)
        empty = self.root / "fresh"
        for root in (install_root, empty):
            self.env.update(REAL_CARGO=shutil.which("cargo"), BROKEN_BINARY=str(root / "bin/ardent"))
            with self.assertRaises(subprocess.CalledProcessError):
                self.just("install", str(root))
            self.assertFalse((root / "bin/plugins/.ardent-installing").exists())
        self.assertEqual(binary.read_bytes(), original)
        self.assertTrue(binary.samefile(original_link))
        self.assertFalse((empty / "bin/ardent").exists())
        for name, file in COMPONENTS.items():
            self.assertFalse((empty / f"bin/plugins/{name}").exists())
            self.assertEqual((install_root / f"bin/plugins/{name}/{file}").read_bytes(), name.encode())
        self.assertEqual(calls.read_text().splitlines(), ["plugin refresh-bundled"])

    def test_foreign_backup_cleanup_does_not_block_the_committed_release(self):
        calls, install_root = self.prepare_install()
        self.just("install")
        packages = install_root / "bin/plugins"
        removal = self.root / "tools/rm"
        removal.write_text("""#!/bin/sh
case "$2" in */plugins/.ardent-retired.*.rust) exit 1 ;; esac
exec "$REAL_RM" "$@"
""")
        removal.chmod(0o755)
        move = self.root / "tools/mv"
        move.write_text("""#!/bin/sh
case "$1" in */plugins/markdown|*/plugins/rust|*/plugins/markdown-task|*/plugins/yaml|*/plugins/datetime)
    test "${1%/*}" = "${2%/*}" || exit 1 ;;
esac
exec "$REAL_MV" "$@"
""")
        move.chmod(0o755)
        self.env.update(REAL_RM=shutil.which("rm"), REAL_MV=shutil.which("mv"))
        result = subprocess.run(["just", "install"], cwd=self.root, env=self.env, check=True,
                                capture_output=True, text=True)
        self.assertFalse((packages / ".ardent-installing").exists())
        retired, = packages.glob(".ardent-retired.*")
        self.assertIn(retired.name, result.stderr)
        self.assertEqual((retired / "format.wasm").read_bytes(), b"rust")
        self.assertEqual(calls.read_text().splitlines(), ["plugin refresh-bundled"] * 2)

    def test_piped_installer_builds_and_installs_from_the_downloaded_snapshot(self):
        calls, _ = self.prepare_install()
        archive = self.root / "source.tar.gz"
        with tarfile.open(archive, "w:gz") as snapshot:
            for name in ("crates", "plugins", "scripts"):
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
        self.assertEqual(calls.read_text().splitlines(), ["plugin refresh-bundled"])
        for name, file in COMPONENTS.items():
            component = self.root / f"installed/bin/plugins/{name}/{file}"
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
