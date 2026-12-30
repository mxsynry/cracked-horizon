"""Exercise the shared mobile catalog, staging and companion package checks."""

import hashlib
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from mobile import build_sources
from mobile.vanilla.verify_package import verify


sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/ci/vendor/pyyaml-6.0.3.zip"))
import yaml  # noqa: E402


class MobileVanillaTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / "vanilla").mkdir()
        self.list = self.root / "vanilla/releases.txt"
        self.catalog = b"26.3\n1.21.1\n"
        self.list.write_bytes(self.catalog)

    def test_catalog_only_accepts_distinct_release_ids(self):
        with patch.object(build_sources, "MOBILE", self.root):
            self.list.write_bytes(b"26.3\r\n1.21.1\r\n")
            self.assertEqual(build_sources.release_catalog(), self.catalog)
            for invalid in ("", "26.3\n26.3", "26.3\n\n", "1.21-fabric", "1.21/..", "1.21?x=2", "1.21 "):
                with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                    self.list.write_text(invalid, encoding="ascii")
                    build_sources.release_catalog()

    def test_stage_checks_revision_and_preserves_existing_files(self):
        checkout = self.root / "source"
        checkout.mkdir()

        def git(*args):
            return subprocess.check_output(["git", *args], cwd=checkout, text=True).strip()

        git("init", "-q")
        (checkout / "LICENSE").write_text("upstream\n", encoding="ascii")
        (checkout / "launcher").write_text("before\n", encoding="ascii")
        git("add", ".")
        git("-c", "user.name=Test", "-c", "user.email=test@example.org", "commit", "-qm", "initial")
        revision = git("rev-parse", "HEAD")
        (self.root / "ios.patch").write_text(
            "--- a/launcher\n+++ b/launcher\n@@ -1 +1 @@\n-before\n+after\n", encoding="ascii"
        )
        pin = dict(repository="test/port", revision=revision, artifact="test",
                   catalog="assets/releases.txt", patches=[{"file": "ios.patch"}])
        destination = checkout / pin["catalog"]
        with patch.object(build_sources, "MOBILE", self.root), patch.dict(
            build_sources.PLATFORMS, {"vanilla-ios": pin}
        ):
            for name in ("sources.json", "build_sources.py"):
                (self.root / name).touch()
            with patch.dict(pin, revision="0" * 40), self.assertRaises(SystemExit):
                build_sources.stage("vanilla-ios", checkout, "distribution")
            self.assertEqual(git("status", "--porcelain"), "")
            build_sources.stage("vanilla-ios", checkout, "distribution")
            self.assertEqual(destination.read_bytes(), self.catalog)
            self.assertEqual(git("show", ":launcher"), "after")
            self.assertEqual(git("show", ":assets/releases.txt"), "26.3\n1.21.1")
            with ZipFile(checkout / "dist/test-build-info.zip") as archive:
                info = json.loads(archive.read("BUILD.json"))
                self.assertEqual(info["catalog_sha256"], hashlib.sha256(self.catalog).hexdigest())
                self.assertEqual(archive.read("vanilla/releases.txt"), self.catalog)
                self.assertEqual(archive.read("LICENSE"), b"upstream\n")
            destination.write_bytes(b"local")
            with self.assertRaises(SystemExit):
                build_sources.stage("vanilla-ios", checkout, "distribution")
            self.assertEqual(destination.read_bytes(), b"local")

    def test_ios_port_restores_the_reference_tree_then_applies_distribution_changes(self):
        checkout = self.root / "source"
        checkout.mkdir()

        def git(*args):
            return subprocess.check_output(["git", *args], cwd=checkout, text=True).strip()

        git("init", "-q")
        (checkout / "LICENSE").write_bytes(b"upstream\n")
        (checkout / "THIRD_PARTY_NOTICES.md").write_bytes(b"notices\n")
        git("add", ".")
        git("-c", "user.name=Test", "-c", "user.email=test@example.org", "commit", "-qm", "initial")
        revision = git("rev-parse", "HEAD")

        (checkout / "engine").write_bytes(b"ported\n")
        git("add", "engine")
        reference_tree = git("write-tree")
        port = b"diff --git a/engine b/engine\nnew file mode 100644\n--- /dev/null\n+++ b/engine\n@@ -0,0 +1 @@\n+ported\n"
        (self.root / "port.patch").write_bytes(port)
        git("rm", "-f", "engine")
        (self.root / "launcher.patch").write_bytes(b"--- a/engine\n+++ b/engine\n@@ -1 +1 @@\n-ported\n+launcher\n")
        for name in ("sources.json", "build_sources.py"):
            (self.root / name).touch()
        pin = dict(repository="horizon-rust/horizon", revision=revision, artifact="ios-test",
                   reference_port=dict(file="port.patch", tree=reference_tree), patches=[{"file": "launcher.patch"}])
        with patch.object(build_sources, "MOBILE", self.root), patch.dict(build_sources.PLATFORMS, {"ios": pin}):
            build_sources.stage("ios", checkout, "distribution")
        self.assertEqual((checkout / "engine").read_bytes(), b"launcher\n")
        with ZipFile(checkout / "dist/ios-test-build-info.zip") as archive:
            self.assertEqual(archive.read("port.patch"), port)
            self.assertEqual(json.loads(archive.read("BUILD.json"))["reference_port"]["tree"], reference_tree)

    @unittest.skipUnless(sys.platform.startswith("linux"), "The APK runs on an Ubuntu runner")
    def test_apk_build_uses_installed_sdk_and_requests_only_missing_packages(self):
        workflow = Path(__file__).resolve().parents[1] / ".github/workflows/vanilla-mobile.yml"
        steps = yaml.safe_load(workflow.read_text(encoding="utf-8"))["jobs"]["android"]["steps"]
        command = next(s["run"] for s in steps if ":app_pojavlauncher:assembleDebug" in s.get("run", ""))
        sdk = self.root / "Android SDK"
        env = dict(os.environ, ANDROID_HOME=str(sdk), PATH=f"{self.root}:{os.environ['PATH']}")

        def executable(path, text):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("#!/bin/bash\nset -eu\n" + text, encoding="utf-8")
            path.chmod(0o755)

        (self.root / "dist").mkdir()
        executable(self.root / "scripts/languagelist_updater.sh", "exit 0")
        executable(self.root / "gradle", """
            [[ "$1" == :app_pojavlauncher:assembleDebug ]]
            out=app_pojavlauncher/build/outputs/apk/debug
            mkdir -p "$out"
            echo built > "$out/app_pojavlauncher-debug.apk"
        """)
        for tool in ("ndk/27.3.13750724/ndk-build", "build-tools/36.0.0/aapt", "build-tools/36.0.0/apksigner"):
            executable(sdk / tool, "exit 0")
        platform = sdk / "platforms/android-37.0/android.jar"
        platform.parent.mkdir(parents=True)
        platform.write_bytes(b"installed")
        # The hosted runner already has the SDK. This pass has no sdkmanager at all.
        subprocess.run(["bash", "-c", command], env=env, cwd=self.root, check=True)
        self.assertEqual((self.root / "dist/Horizon-Vanilla-Android.apk").read_bytes(), b"built\n")

        platform.unlink()
        manager = sdk / "cmdline-tools/latest/bin/sdkmanager"
        executable(manager, """
            [[ "$#" == 2 && "$1" == "--sdk_root=$ANDROID_HOME" && "$2" == 'platforms;android-37.0' ]]
            echo installed > "$ANDROID_HOME/platforms/android-37.0/android.jar"
        """)
        subprocess.run(["bash", "-c", command], env=env, cwd=self.root, check=True)
        self.assertTrue(platform.is_file())

        platform.unlink()
        executable(manager, "exit 0")
        result = subprocess.run(["bash", "-c", command], env=env, cwd=self.root, capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"android-37.0/android.jar", result.stdout)

    def test_android_checks_runtime_and_release_list(self):
        path = self.root / "vanilla.apk"
        with ZipFile(path, "w") as archive:
            archive.writestr("assets/vanilla-releases.txt", self.catalog)
            archive.writestr("lib/arm64-v8a/libexample.so", b"ARM64")
            for part in ("version", "universal.tar.xz"):
                archive.writestr("assets/components/jre/" + part, b"runtime")
        with self.assertRaises(KeyError):
            verify(path, self.catalog)
        with ZipFile(path, "a") as archive:
            archive.writestr("assets/components/jre/bin-arm64.tar.xz", b"runtime")
        verify(path, self.catalog)
        with self.assertRaisesRegex(ValueError, "release lists differ"):
            verify(path, b"1.21.1\n")

    def test_ios_requires_its_launcher_url_scheme_and_runtime(self):
        path = self.root / "vanilla.ipa"
        prefix = "Payload/AngelAuraAmethyst.app/"

        def make(scheme, runtime, launcher=True):
            with ZipFile(path, "w") as archive:
                info = dict(CFBundleIdentifier="dev.horizon.vanilla", CFBundleExecutable="App",
                            CFBundleDisplayName="Horizon Vanilla",
                            CFBundleURLTypes=[dict(CFBundleURLSchemes=[scheme])])
                archive.writestr(prefix + "Info.plist", plistlib.dumps(info))
                archive.writestr(prefix + "App", b"ARM64\0HorizonVanillaHome\0" if launcher else b"ARM64")
                archive.writestr(prefix + "vanilla-releases.txt", self.catalog)
                if runtime:
                    archive.writestr(prefix + "java_runtimes/java-21-openjdk/release", b"21")

        make("amethyst", True)
        with self.assertRaisesRegex(ValueError, "URL scheme"):
            verify(path, self.catalog)
        make("horizonvanilla", False)
        with self.assertRaisesRegex(ValueError, "Java runtime"):
            verify(path, self.catalog)
        make("horizonvanilla", True, launcher=False)
        with self.assertRaisesRegex(ValueError, "Horizon Vanilla launcher"):
            verify(path, self.catalog)
        make("horizonvanilla", True)
        verify(path, self.catalog)
