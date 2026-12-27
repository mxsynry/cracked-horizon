"""Serve Horizon Web privately on loopback with a player's prepared game files."""
import argparse
import hashlib
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import io
import json
from pathlib import Path
import tempfile
from urllib.parse import unquote, urlsplit

import resources


CHUNK = 4 << 20


def parts(site):
    """Index the port's content-addressed parts without making a second copy on disk."""
    ranges = {}
    release = {"version": 1}
    for key, filename, section in [("code", "horizon.wasm", "c"), ("phone", "horizon-phone.wasm", "c"),
                                   ("pack", "resources.bin", "g")]:
        source = site / filename
        if key == "phone" and not source.is_file():
            continue
        listing = []
        with source.open("rb") as stream:
            while data := stream.read(CHUNK):
                digest = hashlib.sha256(data).hexdigest()
                ranges[f"/{section}/{digest}.bin"] = (source, stream.tell() - len(data), len(data))
                listing.append([digest, len(data)])
        release[key] = {"size": source.stat().st_size, "parts": listing}
    index = site / "resources.json"
    digest = hashlib.sha256(index.read_bytes()).hexdigest()
    ranges[f"/g/{digest}.json"] = (index, 0, index.stat().st_size)
    release["manifest"] = [digest, index.stat().st_size]
    (site / "release.json").write_text(json.dumps(release), encoding="utf-8")
    return ranges


def local_server(site, port):
    ranges = parts(site)

    class Handler(SimpleHTTPRequestHandler):
        extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm",
                          ".js": "text/javascript", ".webmanifest": "application/manifest+json"}

        def end_headers(self):
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
            self.send_header("Cross-Origin-Resource-Policy", "same-origin")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Cache-Control", "no-cache")
            super().end_headers()

        def send_head(self):
            if self.headers.get("Host", "") not in {f"{host}:{self.server.server_port}" for host in ("localhost", "127.0.0.1")}:
                self.send_error(403)
                return None
            path = unquote(urlsplit(self.path).path)
            if path in ranges:
                file, offset, size = ranges[path]
                with file.open("rb") as stream:
                    stream.seek(offset)
                    data = stream.read(size)
                self.send_response(200)
                self.send_header("Content-Type", self.guess_type(str(file)))
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                return io.BytesIO(data)
            if path == "/session":
                self.send_response(204)
                self.end_headers()
                return None
            if path == "/":
                self.path = "/index.html"
            local = Path(self.translate_path(self.path))
            if not local.resolve().is_relative_to(site) or not local.is_file():
                self.send_error(404)
                return None
            return super().send_head()

        def __init__(self, *args):
            super().__init__(*args, directory=str(site))

    return ThreadingHTTPServer(("127.0.0.1", port), Handler)


def main():
    import shutil
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("resources", type=Path, help="Prepared Horizon resources folder")
    parser.add_argument("--port", type=int, default=3000)
    args = parser.parse_args()
    home = Path(__file__).resolve().parent
    build = json.loads((home / "BUILD.json").read_text(encoding="utf-8"))
    print(f"Horizon Web needs prepared game files for {build['minecraft']}.")
    with tempfile.TemporaryDirectory(prefix="horizon-web-") as work:
        site = Path(work).resolve() / "site"
        shutil.copytree(home / "site", site)
        resources.SITE = site
        resources.pack(args.resources, build["minecraft"])
        with local_server(site, args.port) as server:
            print(f"Open http://127.0.0.1:{server.server_port}/ in a WebGPU browser. Press Ctrl+C to quit.", flush=True)
            try:
                server.serve_forever()
            except KeyboardInterrupt:
                pass


if __name__ == "__main__":
    main()
