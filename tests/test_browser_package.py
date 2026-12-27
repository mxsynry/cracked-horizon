"""Exercise the browser launcher's local-only server with synthetic game data."""
import hashlib
import http.client
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch


def module(name):
    path = Path(__file__).resolve().parents[1] / "packaging/browser" / (name + ".py")
    spec = importlib.util.spec_from_file_location(name, path)
    loaded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(loaded)
    return loaded


class BrowserPackageTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.site = self.root / "site"
        self.site.mkdir()
        self.resources = module("resources")
        self.resources.SITE = self.site
        with patch.dict(sys.modules, {"resources": self.resources}):
            self.launch = module("launch")

    def test_pack_only_contains_game_data(self):
        game = self.root / "source"
        game.mkdir()
        with self.assertRaises(SystemExit):
            self.resources.pack(game)
        (game / "assets").mkdir()
        (game / "horizon-resources.json").write_text("{}")
        (game / "assets/test.txt").write_bytes(b"sample")
        (game / "game.jar").write_bytes(b"private")
        (game / "accounts.json").write_bytes(b"private")
        (game / "servers.json").write_bytes(b"private")
        (game / "logs").mkdir()
        (game / "logs/latest.log").write_bytes(b"log")
        with self.assertRaisesRegex(SystemExit, "Minecraft 26.4.1"):
            self.resources.pack(game, "26.4.1")
        self.resources.pack(game)
        self.assertEqual((self.site / "resources.bin").read_bytes(), b"sample{}")
        self.assertEqual(json.loads((self.site / "resources.json").read_bytes()),
                         [["assets/test.txt", 6], ["horizon-resources.json", 2]])

    def test_local_server_streams_verified_parts_and_rejects_a_foreign_host(self):
        for name, body in [("horizon.wasm", b"wasm"), ("index.html", b"play"),
                           ("resources.bin", b"abcdefgh"), ("resources.json", b"[]")]:
            (self.site / name).write_bytes(body)
        self.launch.CHUNK = 4
        server = self.launch.local_server(self.site.resolve(), 0)
        self.addCleanup(server.server_close)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.shutdown)
        conn = http.client.HTTPConnection(*server.server_address, timeout=5)
        self.addCleanup(conn.close)
        conn.request("GET", "/")
        page = conn.getresponse()
        self.assertEqual(page.read(), b"play")
        self.assertEqual(page.getheader("Cross-Origin-Opener-Policy"), "same-origin")
        self.assertEqual(page.getheader("Cross-Origin-Embedder-Policy"), "require-corp")
        conn.request("GET", "/release.json")
        manifest = json.loads(conn.getresponse().read())
        digest = hashlib.sha256(b"efgh").hexdigest()
        self.assertEqual(manifest["pack"]["parts"][1], [digest, 4])
        conn.request("GET", f"/g/{digest}.bin")
        self.assertEqual(conn.getresponse().read(), b"efgh")
        conn.request("GET", "/resources.bin", headers={"Host": "other.example"})
        self.assertEqual(conn.getresponse().status, 403)
