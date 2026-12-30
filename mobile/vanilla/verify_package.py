"""Check the exact release handoff assets inside the packaged apps."""

import argparse
from pathlib import Path
import plistlib
from zipfile import ZipFile


def verify(package: Path, catalog: bytes) -> None:
    with ZipFile(package) as archive:
        names = archive.namelist()
        if package.suffix == ".apk":
            path = "assets/vanilla-releases.txt"
            for item in ("version", "universal.tar.xz", "bin-arm64.tar.xz"):
                if not archive.getinfo(f"assets/components/jre/{item}").file_size:
                    raise ValueError(f"Empty runtime component {item}")
            if not any(name.startswith("lib/arm64-v8a/") and name.endswith(".so") for name in names):
                raise ValueError("No Android ARM64 libraries")
        elif package.suffix == ".ipa":
            prefix = "Payload/AngelAuraAmethyst.app/"
            info = plistlib.loads(archive.read(prefix + "Info.plist"))
            if info["CFBundleIdentifier"] != "dev.horizon.vanilla" or not any(
                "horizonvanilla" in item["CFBundleURLSchemes"] for item in info["CFBundleURLTypes"]
            ):
                raise ValueError("Wrong iOS Vanilla companion identity or URL scheme")
            executable = archive.read(prefix + info["CFBundleExecutable"])
            if info.get("CFBundleDisplayName") != "Horizon Vanilla" or b"HorizonVanillaHome\0" not in executable:
                raise ValueError("iOS companion is missing the Horizon Vanilla launcher")
            if not any(name.startswith(prefix + "java_runtimes/") and name.endswith("/release") for name in names):
                raise ValueError("iOS companion is missing its Java runtime")
            path = prefix + "vanilla-releases.txt"
        else:
            raise ValueError("Expected an APK or IPA")
        if names.count(path) != 1 or archive.read(path) != catalog:
            raise ValueError("Companion and launcher release lists differ")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    verify(parser.parse_args().package, Path(__file__).with_name("releases.txt").read_bytes())
