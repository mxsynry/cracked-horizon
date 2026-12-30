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


def check_revision(source: Path, pin: dict) -> None:
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True).strip()
    if head != pin["revision"]:
        raise SystemExit(f"Expected {pin['repository']} at {pin['revision']}, found {head}")


def stage_reference_port(source: Path, reference: dict) -> dict:
    """Restore the credited iOS port on the official base and verify its exact Git tree."""
    patch = MOBILE / reference["file"]
    subprocess.run(["git", "apply", "--index", "--whitespace=nowarn", patch], cwd=source, check=True)
    actual = subprocess.check_output(["git", "write-tree"], cwd=source, text=True).strip()
    if actual != reference["tree"]:
        raise SystemExit(f"Expected iOS reference tree {reference['tree']}, found {actual}")
    return dict(reference, sha256=hashlib.sha256(patch.read_bytes()).hexdigest())


def stage_overlay(source: Path, overlay: Path, pin: dict) -> str:
    """Import only explicitly selected files from the pinned Android fork."""
    check_revision(overlay, pin)
    manifest = (MOBILE / pin["files"]).read_bytes()
    paths = json.loads(manifest)
    if not paths or len(paths) != len(set(paths)):
        raise SystemExit("Expected distinct Starling source files")
    tree = subprocess.check_output(["git", "ls-tree", "-r", "-z", "HEAD"], cwd=overlay)
    tracked = {}
    for row in tree.rstrip(b"\0").split(b"\0"):
        if not row:
            continue
        metadata, path = row.split(b"\t", 1)
        mode, kind, digest = metadata.decode("ascii").split()
        if kind == "blob" and mode in ("100644", "100755"):
            tracked[path.decode("utf-8")] = (mode, digest)
    # Check the entire selection before writing. Never follow a link in a
    # destination ancestor or overwrite local files in a developer checkout.
    files = []
    targets = set()
    for name in paths:
        if name not in tracked or ".." in Path(name).parts or Path(name).is_absolute():
            raise SystemExit(f"Invalid overlay source {name}")
        target = name
        for prefix, folder in pin.get("relocations", {}).items():
            if name.startswith(prefix):
                target = folder + name.removeprefix(prefix)
                break
        relative = Path(target)
        if (relative.is_absolute() or ".." in relative.parts or ".git" in relative.parts
                or relative.as_posix() in targets):
            raise SystemExit(f"Invalid overlay destination {target}")
        targets.add(relative.as_posix())
        destination = source / relative
        if (destination.exists() or destination.is_symlink()
                or any(parent.is_file() for parent in destination.parents)
                or destination.parent.resolve() != source.resolve() / relative.parent):
            raise SystemExit(f"Overlay would overwrite or redirect {destination}")
        mode, digest = tracked[name]
        original = overlay / name
        if (not original.is_file() or original.is_symlink()
                or original.parent.resolve() != overlay.resolve() / Path(name).parent):
            raise SystemExit(f"Overlay source is missing or redirected: {name}")
        data = original.read_bytes()
        actual = hashlib.sha1(f"blob {len(data)}\0".encode() + data).hexdigest()
        if actual != digest:
            raise SystemExit(f"Modified overlay source {name}")
        files.append((destination, mode, data))
    for destination, mode, data in files:
        destination.parent.mkdir(exist_ok=True, parents=True)
        with destination.open("xb") as output:
            output.write(data)
        destination.chmod(0o755 if mode == "100755" else 0o644)
    subprocess.run(["git", "add", "--sparse", "-f", "--", *sorted(targets)], cwd=source, check=True)
    return hashlib.sha256(manifest).hexdigest()


def shared_file(relative: Path) -> Path:
    tracked = MOBILE.parent / relative
    return tracked if tracked.is_file() else MOBILE / "distribution" / relative


def stage_shared(platform: str, source: Path) -> list[dict[str, str]]:
    """Install tracked, reusable modules at their declared paths in each pinned source."""
    manifest = MOBILE / "shared/sources.json"
    if not manifest.is_file():
        return []
    shared = json.loads(manifest.read_text(encoding="utf-8"))
    staged = []
    destinations = set()
    for item in shared.get(platform, []):
        original = Path(item["file"])
        target = Path(item["path"])
        if (original.is_absolute() or target.is_absolute() or ".." in original.parts
                or ".." in target.parts or ".git" in target.parts or target in destinations):
            raise SystemExit("Invalid shared mobile source mapping")
        destinations.add(target)
        destination = source / target
        if (destination.exists() or destination.is_symlink()
                or destination.parent.resolve() != source.resolve() / target.parent):
            raise SystemExit(f"Shared mobile source would overwrite or redirect {target}")
        data = shared_file(original).read_bytes()
        destination.parent.mkdir(parents=True, exist_ok=True)
        with destination.open("xb") as output:
            output.write(data)
        staged.append(dict(item, sha256=hashlib.sha256(data).hexdigest()))
    if destinations:
        subprocess.run(["git", "add", "-f", "--sparse", "--", *sorted(destinations)],
                       cwd=source, check=True)
    return staged


def stage(platform: str, source: Path, distribution_revision: str, overlay: Path | None = None) -> None:
    pin = PLATFORMS[platform]
    check_revision(source, pin)
    details = dict(pin, distribution_revision=distribution_revision)
    if "catalog" in pin:
        catalog = release_catalog()
        destination = source / pin["catalog"]
        if destination.exists() or destination.is_symlink():
            raise SystemExit(f"Release catalog would overwrite {destination}")
    if "overlay" in pin:
        if overlay is None:
            raise SystemExit(f"{platform} requires --overlay pointing to its pinned checkout")
        details["overlay_sha256"] = stage_overlay(source, overlay, pin["overlay"])
    if "reference_port" in pin:
        details["reference_port"] = stage_reference_port(source, pin["reference_port"])
    baseline = subprocess.check_output(["git", "write-tree"], cwd=source, text=True).strip()
    paths = [MOBILE / patch["file"] for patch in pin["patches"]]
    subprocess.run(["git", "apply", "--index", "--whitespace=error", *paths], cwd=source, check=True)
    shared = stage_shared(platform, source)
    if shared:
        details["shared_sources"] = shared
    if "catalog" in pin:
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(catalog)
        subprocess.run(["git", "add", "-f", "--sparse", "--", pin["catalog"]], cwd=source, check=True)
        details["catalog_sha256"] = hashlib.sha256(catalog).hexdigest()
    subprocess.run(["git", "diff", "--cached", "--check", baseline], cwd=source, check=True)
    details["source_tree"] = subprocess.check_output(["git", "write-tree"], cwd=source, text=True).strip()
    details["patches"] = [
        dict(patch, sha256=hashlib.sha256(path.read_bytes()).hexdigest())
        for patch, path in zip(pin["patches"], paths, strict=True)
    ]
    dist = source / "dist"
    dist.mkdir(exist_ok=True)
    with ZipFile(dist / f"{pin['artifact']}-build-info.zip", "w", ZIP_DEFLATED) as archive:
        archive.writestr("BUILD.json", json.dumps(details, indent=2) + "\n")
        if "reference_port" in pin:
            port_file = pin["reference_port"]["file"]
            archive.write(MOBILE / port_file, port_file)
        if "catalog" in pin:
            archive.writestr("vanilla/releases.txt", catalog)
        if "overlay" in pin:
            manifest = pin["overlay"]["files"]
            archive.write(MOBILE / manifest, manifest)
        for notice in pin.get("licenses", []):
            archive.write(MOBILE / notice, notice)
        archive.write(MOBILE / "build_sources.py", "build_sources.py")
        archive.write(MOBILE / "sources.json", "sources.json")
        if shared:
            archive.write(MOBILE / "shared/sources.json", "shared/sources.json")
            for item in shared:
                archive.write(shared_file(Path(item["file"])), "distribution/" + item["file"])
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
    apply.add_argument("--overlay", type=Path)
    args = cli.parse_args()
    if args.command == "pin":
        with args.github_output.open("a", encoding="utf-8") as output:
            for key in ("repository", "revision"):
                output.write(f"{key}={PLATFORMS[args.platform][key]}\n")
            if "overlay" in PLATFORMS[args.platform]:
                for key in ("repository", "revision"):
                    output.write(f"overlay_{key}={PLATFORMS[args.platform]['overlay'][key]}\n")
    else:
        stage(args.platform, args.source, args.distribution_revision, args.overlay)
