"""Validate the browser artifact before upload."""
import hashlib
import json
from pathlib import Path
import re
import sys


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(root):
    record = json.loads((root / "BUILD.json").read_text(encoding="utf-8"))
    names = {path.relative_to(root).as_posix() for path in root.rglob("*") if path.is_file()}
    if names != set(record["sha256"]) | {"BUILD.json"}:
        raise ValueError("Unlisted or missing browser files")
    for name, digest in record["sha256"].items():
        path = root / name
        if path.is_symlink() or checksum(path) != digest:
            raise ValueError(f"Bad browser file {name}")
    site = root / "site"
    if any((site / name).exists() for name in ("resources.bin", "resources.json", "media", "release.json", "g")):
        raise ValueError("Remove private resources from the package")
    with (site / "horizon.wasm").open("rb") as stream:
        if stream.read(8) != b"\0asm\x01\0\0\0" or stream.seek(0, 2) < 1 << 20:
            raise ValueError("Incomplete WebAssembly game")
    index = (site / "index.html").read_text(encoding="utf-8")
    for name in re.findall(r'(?:href|src)="\./([^"#?]+)', index):
        if not (site / name).is_file():
            raise ValueError(f"Missing launcher asset {name}")
    for name in ("shell.js", "game-worker.js", "main.js", "wasi/index.js", "sw.js"):
        if not (site / name).is_file():
            raise ValueError(f"Missing {name}")
    worker = (site / "game-worker.js").read_text(encoding="utf-8")
    if re.search(r"^\s*import\s", worker, re.MULTILINE):
        raise ValueError("The game worker must be bundled for its blob URL")
    print(f"Verified {len(names)} browser files for {record['revision']}")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
