"""Verify the native engine and runtime payloads of the Starling ARM64 APK."""

import argparse
import hashlib
from io import BytesIO
import json
from pathlib import Path
import struct
from zipfile import ZipFile


def verify(path: Path) -> None:
    with ZipFile(path) as apk:
        if len(set(apk.namelist())) != len(apk.namelist()) or apk.testzip() is not None:
            raise ValueError("Duplicate or damaged APK entry")
        for name in ("AndroidManifest.xml", "classes.dex", "assets/lowbudget.zip",
                     "assets/StarlingVisuals.zip", "assets/prepare-kit.zip"):
            if apk.getinfo(name).file_size == 0:
                raise ValueError(f"Empty APK asset {name}")
        for name in ("libhorizon_android.so", "libstarling_java.so", "libstarling_javac.so",
                     "libc++_shared.so"):
            with apk.open(f"lib/arm64-v8a/{name}") as binary:
                header = binary.read(64)
                if (len(header) != 64 or header[:6] != b"\x7fELF\x02\x01"
                        or struct.unpack_from("<H", header, 18)[0] != 183):
                    raise ValueError(f"{name} is not a 64-bit ARM ELF file")
        with apk.open("assets/horizon-wasm-std.wasm") as wasm:
            if wasm.read(8) != b"\x00asm\x01\0\0\0" or not wasm.read(1):
                raise ValueError("Missing or invalid Horizon Wasm standard library")
        for asset in ("lowbudget", "StarlingVisuals"):
            with ZipFile(BytesIO(apk.read(f"assets/{asset}.zip"))) as bundle:
                if not bundle.namelist() or bundle.testzip() is not None:
                    raise ValueError(f"Missing or damaged {asset} pack")
        with ZipFile(BytesIO(apk.read("assets/prepare-kit.zip"))) as kit:
            if kit.testzip() is not None:
                raise ValueError("Damaged preparation kit")
            pins = json.loads(kit.read("research-lock.json"))
            classes = json.loads(kit.read("exporters/manifest.json"))["classes"]
            if not pins["minecraft"]["version"] or not classes:
                raise ValueError("Missing resource version or exporter classes")
            actual = {name for name in kit.namelist() if name.endswith(".class")}
            if actual != {"exporters/" + name for name in classes}:
                raise ValueError("Exporter classes differ from the preparation manifest")
            for name, checksum in classes.items():
                data = kit.read("exporters/" + name)
                if not data or hashlib.sha256(data).hexdigest() != checksum:
                    raise ValueError(f"Missing or damaged exporter {name}")
        if any(name.lower().endswith(".jar") for name in apk.namelist() + kit.namelist()):
            raise ValueError("The APK must not include game jars")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apk", type=Path)
    verify(parser.parse_args().apk)
