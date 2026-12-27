"""Ship the two separately installable apps for one platform in a single download."""

import argparse
import hashlib
import json
from pathlib import Path
import plistlib
from zipfile import ZIP_STORED, ZipFile

from mobile.build_sources import PLATFORMS, release_catalog
from mobile.vanilla.verify_package import verify


def validate_native(path: Path, platform: str, commit: str, catalog: bytes) -> None:
    with ZipFile(path) as app:
        if platform == "ios":
            root = "Payload/HorizonGame.app/"
            launcher = root + "Frameworks/HorizonLauncherKit.framework/"
            info = plistlib.loads(app.read(root + "Info.plist"))
            if (info.get("CFBundleIdentifier") != "dev.horizon.game"
                    or info.get("CFBundleExecutable") != "Horizon"
                    or info.get("HorizonBuildCommit") != commit
                    or app.read(launcher + "vanilla-releases.txt") != catalog):
                raise ValueError("Expected the native Horizon app, launcher and matching Java catalog")
            required = [root + "Horizon", launcher + "HorizonLauncherKit"]
        else:
            required = ["AndroidManifest.xml", "lib/arm64-v8a/libhorizon_android.so"]
        names = app.namelist()
        for name in required:
            if names.count(name) != 1 or not app.getinfo(name).file_size:
                raise ValueError(f"Expected one nonempty {name} in {path.name}")


def package(platform: str, folder: Path, commit: str) -> Path:
    catalog = release_catalog()
    catalog_hash = hashlib.sha256(catalog).hexdigest()
    files = []
    for key in (platform, "vanilla-" + platform):
        pin = PLATFORMS[key]
        name = pin["artifact"]
        metadata = folder / f"{name}-build-info.zip"
        with ZipFile(metadata) as archive:
            build = json.loads(archive.read("BUILD.json"))
            if (build.get("distribution_revision") != commit or build.get("revision") != pin["revision"]
                    or build.get("artifact") != name or build.get("catalog_sha256") != catalog_hash
                    or archive.read("vanilla/releases.txt") != catalog):
                raise ValueError(f"Build information mismatch for {name}")
        suffix = ".apk" if platform == "android" else ("-unsigned.ipa" if key == "ios" else ".ipa")
        binary = folder / (name + suffix)
        if key == platform:
            validate_native(binary, platform, commit, catalog)
        else:
            verify(binary, catalog)
        files.extend((binary, metadata))

    label = "iOS" if platform == "ios" else "Android"
    target = folder / f"Install-Horizon-{label}.zip"
    sums = []
    with ZipFile(target, "x", ZIP_STORED) as archive:
        for file in files:
            with file.open("rb") as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            sums.append(f"{digest}  {file.name}\n")
            archive.write(file, file.name)
        archive.writestr("SHA256SUMS", "".join(sums))
    return target


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=("android", "ios"))
    parser.add_argument("folder", type=Path)
    parser.add_argument("commit")
    args = parser.parse_args()
    print(package(args.platform, args.folder, args.commit))
