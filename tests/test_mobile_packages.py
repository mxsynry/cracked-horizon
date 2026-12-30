"""Build real ZIP containers with tiny fixture payloads for both mobile distributions."""

import hashlib
import json
from pathlib import Path
import plistlib
import tempfile
import unittest
from zipfile import ZipFile

from mobile.build_sources import PLATFORMS, release_catalog
from mobile.package_pair import package


class MobilePackageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.catalog = release_catalog()
        self.commit = "c" * 40

    def metadata(self, key, revision=None):
        pin = PLATFORMS[key]
        path = self.root / (pin["artifact"] + "-build-info.zip")
        with ZipFile(path, "w") as archive:
            info = dict(pin, distribution_revision=revision or self.commit,
                        catalog_sha256=hashlib.sha256(self.catalog).hexdigest())
            archive.writestr("BUILD.json", json.dumps(info))
            archive.writestr("vanilla/releases.txt", self.catalog)

    def ios(self):
        self.metadata("ios")
        self.metadata("vanilla-ios")
        root = "Payload/HorizonGame.app/"
        launcher = root + "Frameworks/HorizonLauncherKit.framework/"
        with ZipFile(self.root / "Horizon-Mobile-iOS-unsigned.ipa", "w") as archive:
            archive.writestr(root + "Info.plist", plistlib.dumps(dict(
                CFBundleIdentifier="dev.horizon.game", CFBundleExecutable="Horizon",
                HorizonBuildCommit=self.commit)))
            archive.writestr(root + "Horizon", b"native game")
            archive.writestr(launcher + "HorizonLauncherKit", b"launcher")
            archive.writestr(launcher + "vanilla-releases.txt", self.catalog)
        root = "Payload/AngelAuraAmethyst.app/"
        with ZipFile(self.root / "Horizon-Vanilla-iOS.ipa", "w") as archive:
            archive.writestr(root + "Info.plist", plistlib.dumps(dict(
                CFBundleIdentifier="dev.horizon.vanilla", CFBundleExecutable="App",
                CFBundleDisplayName="Horizon Vanilla",
                CFBundleURLTypes=[dict(CFBundleURLSchemes=["horizonvanilla"])])))
            archive.writestr(root + "App", b"java\0HorizonVanillaHome\0")
            archive.writestr(root + "java_runtimes/17/release", b"runtime")
            archive.writestr(root + "vanilla-releases.txt", self.catalog)

    def android(self):
        self.metadata("android")
        self.metadata("vanilla-android")
        with ZipFile(self.root / "Horizon-Mobile-Android-arm64.apk", "w") as archive:
            archive.writestr("AndroidManifest.xml", b"manifest")
            archive.writestr("lib/arm64-v8a/libhorizon_android.so", b"native")
        with ZipFile(self.root / "Horizon-Vanilla-Android.apk", "w") as archive:
            archive.writestr("assets/vanilla-releases.txt", self.catalog)
            archive.writestr("lib/arm64-v8a/libexample.so", b"java")
            for part in ("version", "universal.tar.xz", "bin-arm64.tar.xz"):
                archive.writestr("assets/components/jre/" + part, b"runtime")

    def test_complete_archives_are_self_contained(self):
        for platform, suffix in (("ios", ".ipa"), ("android", ".apk")):
            getattr(self, platform)()
            with ZipFile(package(platform, self.root, self.commit)) as archive:
                self.assertEqual(len(archive.namelist()), 5)
                self.assertEqual(sum(item.endswith(suffix) for item in archive.namelist()), 2)
                sums = archive.read("SHA256SUMS").decode().splitlines()
                self.assertEqual(len(sums), 4)
                for row in sums:
                    digest, name = row.split("  ")
                    self.assertEqual(digest, hashlib.sha256(archive.read(name)).hexdigest())
                    self.assertEqual(archive.read(name), (self.root / name).read_bytes())

    def test_never_package_amethyst_as_horizon(self):
        self.ios()
        native = self.root / "Horizon-Mobile-iOS-unsigned.ipa"
        native.unlink()
        with self.assertRaises(FileNotFoundError):
            package("ios", self.root, self.commit)
        native.write_bytes((self.root / "Horizon-Vanilla-iOS.ipa").read_bytes())
        with self.assertRaises(KeyError):
            package("ios", self.root, self.commit)
        self.assertFalse((self.root / "Install-Horizon-iOS.zip").exists())

    def test_no_mixed_commits(self):
        self.android()
        self.metadata("vanilla-android", "d" * 40)
        with self.assertRaisesRegex(ValueError, "information mismatch"):
            package("android", self.root, self.commit)
