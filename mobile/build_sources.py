"""Pin mobile sources and apply the Horizon Offline source changes before building."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile


MOBILE = Path(__file__).resolve().parent
PLATFORMS = json.loads((MOBILE / "sources.json").read_text(encoding="utf-8"))


def stage(platform: str, source: Path, distribution_revision: str) -> None:
    pin = PLATFORMS[platform]
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True).strip()
    if head != pin["revision"]:
        raise SystemExit(f"Expected {pin['repository']} at {pin['revision']}, found {head}")
    paths = [MOBILE / patch["file"] for patch in pin["patches"]]
    subprocess.run(["git", "apply", "--index", "--whitespace=error", *paths], cwd=source, check=True)
    subprocess.run(["git", "diff", "--cached", "--check"], cwd=source, check=True)

    details = dict(pin, distribution_revision=distribution_revision)
    details["patches"] = [
        dict(patch, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
        for patch, path in zip(pin["patches"], paths, strict=True)
    ]
    dist = source / "dist"
    dist.mkdir(exist_ok=True)
    with ZipFile(dist / f"{pin['artifact']}-build-info.zip", "w", ZIP_DEFLATED) as archive:
        archive.writestr("BUILD.json", json.dumps(details, indent=2) + "\n")
        for path in paths:
            archive.write(path, path.relative_to(MOBILE))
        for name in ("LICENSE", "THIRD_PARTY_NOTICES.md"):
            archive.write(source / name, name)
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
