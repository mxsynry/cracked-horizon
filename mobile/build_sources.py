"""Pin mobile sources and apply the Horizon Offline source changes before building."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile


MOBILE = Path(__file__).resolve().parent
PLATFORMS = json.loads((MOBILE / "sources.json").read_text(encoding="utf-8"))


def release_catalog() -> bytes:
    """Build one exact allowlist for both launchers and both receiving apps."""
    versions = (MOBILE / "vanilla/releases.txt").read_text(encoding="utf-8").splitlines()
    if not versions or len(versions) != len(set(versions)) or not all(
        re.fullmatch(r"[1-9][0-9]?\.[0-9]{1,2}(?:\.[0-9]{1,2})?", version)
        for version in versions
    ):
        raise ValueError("Expected unique numeric Java releases, one per line")
    return ("\n".join(versions) + "\n").encode("ascii")


def stage(platform: str, source: Path, distribution_revision: str) -> None:
    pin = PLATFORMS[platform]
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True).strip()
    if head != pin["revision"]:
        raise SystemExit(f"Expected {pin['repository']} at {pin['revision']}, found {head}")
    catalog = release_catalog()
    destination = source / pin["catalog"]
    if destination.exists() or destination.is_symlink():
        raise SystemExit(f"Release catalog would overwrite {destination}")
    paths = [MOBILE / patch["file"] for patch in pin["patches"]]
    subprocess.run(["git", "apply", "--index", "--whitespace=error", *paths], cwd=source, check=True)
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(catalog)
    subprocess.run(["git", "add", "-f", "--sparse", "--", pin["catalog"]], cwd=source, check=True)
    subprocess.run(["git", "diff", "--cached", "--check"], cwd=source, check=True)

    details = dict(pin, distribution_revision=distribution_revision)
    details["catalog_sha256"] = hashlib.sha256(catalog).hexdigest()
    details["patches"] = [
        dict(patch, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
        for patch, path in zip(pin["patches"], paths, strict=True)
    ]
    dist = source / "dist"
    dist.mkdir(exist_ok=True)
    with ZipFile(dist / f"{pin['artifact']}-build-info.zip", "w", ZIP_DEFLATED) as archive:
        archive.writestr("BUILD.json", json.dumps(details, indent=2) + "\n")
        archive.writestr("vanilla/releases.txt", catalog)
        archive.write(MOBILE / "build_sources.py", "build_sources.py")
        archive.write(MOBILE / "sources.json", "sources.json")
        if platform == "vanilla-android":
            archive.write(MOBILE / "vanilla/android_jre.sh", "vanilla/android_jre.sh")
        for path in paths:
            archive.write(path, path.relative_to(MOBILE))
        archive.write(source / "LICENSE", "LICENSE")
        if not platform.startswith("vanilla-") or (source / "THIRD_PARTY_NOTICES.md").is_file():
            archive.write(source / "THIRD_PARTY_NOTICES.md", "THIRD_PARTY_NOTICES.md")
        for license_file in sorted((source / "LICENSES").rglob("*")):
            if license_file.is_file():
                archive.write(license_file, license_file.relative_to(source))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("platform", choices=PLATFORMS)
    commands = cli.add_subparsers(dest="command", required=True)
    pin = commands.add_parser("pin")
    pin.add_argument("github_output", type=Path)
    apply = commands.add_parser("stage")
    apply.add_argument("source", type=Path)
    apply.add_argument("distribution_revision")
    args = cli.parse_args()
    if args.command == "pin":
        with args.github_output.open("a", encoding="utf-8") as output:
            for key in ("repository", "revision"):
                output.write(f"{key}={PLATFORMS[args.platform][key]}\n")
    else:
        stage(args.platform, args.source, args.distribution_revision)
