"""Exercise source selection and APK validation without an Android SDK."""

import hashlib
from io import BytesIO
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from mobile import build_sources
from mobile.starling.verify_apk import verify


def git(folder, *args):
    return subprocess.check_output(["git", *args], cwd=folder, text=True).strip()


class StarlingSourceTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.base = self.root / "base"
        self.fork = self.root / "fork"
        for folder in (self.base, self.fork):
            folder.mkdir()
            git(folder, "init", "-q")
        (self.fork / "ui").mkdir()
        (self.fork / "touch.rs").write_bytes(b"touch")
        (self.fork / "ui/menu.rs").write_bytes(b"menu")
        (self.fork / "unselected.rs").write_bytes(b"ignore")
        git(self.fork, "add", ".")
        git(self.fork, "-c", "user.email=test@example.org", "-c", "user.name=Test",
            "commit", "-qm", "overlay")
        self.pin = dict(repository="test/fork", revision=git(self.fork, "rev-parse", "HEAD"),
                        files="files.json", relocations={"ui/": "catalog/"})
        (self.root / "files.json").write_text(json.dumps(["touch.rs", "ui/menu.rs"]), encoding="utf-8")

    def stage(self):
        with patch.object(build_sources, "MOBILE", self.root):
            return build_sources.stage_overlay(self.base, self.fork, self.pin)

    def test_only_selected_files_staged_at_destination(self):
        self.assertEqual(len(self.stage()), 64)
        self.assertEqual(git(self.base, "ls-files").splitlines(), ["catalog/menu.rs", "touch.rs"])
        self.assertEqual((self.base / "catalog/menu.rs").read_bytes(), b"menu")

    def test_dirty_fork_aborts_before_any_copy(self):
        (self.fork / "ui/menu.rs").write_bytes(b"modified")
        with self.assertRaisesRegex(SystemExit, "Modified"):
            self.stage()
        self.assertFalse((self.base / "touch.rs").exists())

    def test_preserves_existing_files(self):
        (self.base / "catalog").mkdir()
        existing = self.base / "catalog/menu.rs"
        existing.write_bytes(b"existing")
        with self.assertRaisesRegex(SystemExit, "overwrite"):
            self.stage()
        self.assertFalse((self.base / "touch.rs").exists())
        self.assertEqual(existing.read_bytes(), b"existing")

    def test_rejects_redirected_source_and_target(self):
        try:
            (self.base / "catalog").symlink_to(self.root, target_is_directory=True)
        except (OSError, NotImplementedError):
            self.skipTest("Symlinks unavailable")
        with self.assertRaisesRegex(SystemExit, "redirect"):
            self.stage()
        self.assertFalse((self.root / "menu.rs").exists())
        (self.base / "catalog").unlink()
        (self.fork / "ui").rename(self.root / "original")
        (self.fork / "ui").symlink_to(self.root / "original", target_is_directory=True)
        with self.assertRaisesRegex(SystemExit, "redirect"):
            self.stage()
        self.assertFalse((self.base / "touch.rs").exists())


def archive(entries):
    buffer = BytesIO()
    with ZipFile(buffer, "w") as bundle:
        for name, data in entries.items():
            bundle.writestr(name, data)
    buffer.seek(0)
    return buffer


class StarlingApkTests(unittest.TestCase):
    def apk(self, *, machine=183, wasm=b"\0asm\1\0\0\0\1", exporter=b"class"):
        kit = archive({
            "research-lock.json": json.dumps({"minecraft": {"version": "test-release"}}),
            "exporters/manifest.json": json.dumps({"classes": {"Test.class": hashlib.sha256(b"class").hexdigest()}}),
            "exporters/Test.class": exporter,
        })
        pack = archive({"pack.mcmeta": "{}"}).getvalue()
        entries = {
            "AndroidManifest.xml": b"manifest",
            "classes.dex": b"dex",
            "assets/prepare-kit.zip": kit.getvalue(),
            "assets/lowbudget.zip": pack,
            "assets/StarlingVisuals.zip": pack,
            "assets/horizon-wasm-std.wasm": wasm,
        }
        elf = b"\x7fELF\x02\x01" + bytes(12) + machine.to_bytes(2, "little") + bytes(44)
        for lib in ("horizon_android", "starling_java", "starling_javac", "c++_shared"):
            entries[f"lib/arm64-v8a/lib{lib}.so"] = elf
        return archive(entries)

    def test_arm64_payload(self):
        verify(self.apk())

    def test_incomplete_or_incompatible_payload(self):
        for kwargs in (dict(machine=62), dict(wasm=b"\0asm\1\0\0\0"), dict(exporter=b""), dict(exporter=b"changed")):
            with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                verify(self.apk(**kwargs))
