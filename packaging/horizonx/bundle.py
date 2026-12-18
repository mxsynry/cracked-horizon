"""Build or download the pinned HorizonsX engine and verify every file before packaging."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
from urllib.request import urlopen


MANIFEST = json.loads(Path(__file__).with_name("engine.json").read_text(encoding="utf-8"))


NATIVE = ("macos-arm64", "macos-x64", "windows-arm64")


def native_engine(platform: str, source: Path) -> Path:
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True).strip()
    if revision != MANIFEST["revision"] or platform not in NATIVE:
        raise SystemExit("Unexpected HorizonX revision or native platform")
    subprocess.run(
        [sys.executable, "tools/v2/paper_build.py", "hostregions", "--stage-only"],
        cwd=source / "horizonsx", check=True,
    )
    stage = source / "build/horizonsx-paper/stage"
    target = source / "build/target"
    subprocess.run(
        ["cargo", "build", "--locked", "--profile", "fast", "--no-default-features",
         "-p", "horizon-client", "--bin", "horizon-client", "--target-dir", str(target)],
        cwd=stage, check=True,
    )
    exe = target / "fast/horizon-client"
    if platform == "windows-arm64":
        exe = exe.with_suffix(".exe")
        tool = Path(__file__).resolve().parents[2] / "tools/check_pe_arch.py"
        subprocess.run([sys.executable, str(tool), "arm64", str(exe)], check=True)
    else:
        arch = subprocess.check_output(["lipo", "-archs", str(exe)], text=True).strip()
        if arch != {"macos-arm64": "arm64", "macos-x64": "x86_64"}[platform]:
            raise SystemExit(f"Unexpected HorizonX architecture: {arch}")
        subprocess.run(["codesign", "--force", "--sign", "-", str(exe)], check=True)
        subprocess.run(["codesign", "--verify", "--strict", str(exe)], check=True)
    return exe


def bundle(platform: str, destination: Path, source: Path | None = None) -> None:
    compiled = native_engine(platform, source.resolve()) if source else None
    if compiled:
        with compiled.open("rb") as binary:
            digest = hashlib.sha256()
            for chunk in iter(lambda: binary.read(1024 * 1024), b""):
                digest.update(chunk)
        MANIFEST["platforms"][platform] = [{"path": compiled.name, "sha256": digest.hexdigest()}]
    elif platform in NATIVE:
        raise SystemExit("This target requires --source")
    base = f"https://raw.githubusercontent.com/{MANIFEST['repository']}/{MANIFEST['revision']}"
    destination = destination.resolve()
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as staging:
        package = Path(staging) / "horizonsx"
        package.mkdir()
        files = MANIFEST["platforms"][platform]
        for entry in [*files, *MANIFEST["notices"]]:
            relative = entry["path"]
            target = package / Path(relative).name
            if compiled and entry in files:
                shutil.copy2(compiled, target)
            else:
                with urlopen(f"{base}/{relative}", timeout=60) as response, target.open("wb") as output:
                    shutil.copyfileobj(response, output)
            digest = hashlib.sha256()
            with target.open("rb") as content:
                for chunk in iter(lambda: content.read(1024 * 1024), b""):
                    digest.update(chunk)
            if digest.hexdigest() != entry["sha256"]:
                raise SystemExit(f"HorizonsX checksum mismatch for {relative}")

        program = package / Path(files[0]["path"]).name
        program.chmod(0o755)
        scratch = Path(staging) / "smoke"
        scratch.mkdir()
        env = dict(os.environ, **{
            "HORIZON_HOME": str(scratch / "game"),
            "HORIZON_LAUNCHER_HOME": str(scratch / "launcher"),
            "XDG_CONFIG_HOME": str(scratch / "config"),
            "XDG_DATA_HOME": str(scratch / "data"),
            "HORIZON_LAUNCHER_NO_SELF_UPDATE": "1",
            "HORIZON_NO_AUDIO": "1",
        })
        result = subprocess.run(
            [str(program), "--home", str(scratch), "--launch-api"],
            cwd=scratch, env=env, capture_output=True, text=True, check=True, timeout=30,
        )
        api = json.loads(result.stdout)
        if api["minecraft"] != MANIFEST["minecraft"] or not any(
            option["name"] == "--resources" for option in api["options"]
        ):
            raise SystemExit("HorizonsX does not support the expected game version and launch API")

        # Initializing settings exercises the supervisor's dedicated flags without loading a world.
        subprocess.run(
            [str(program), "--home", str(scratch), "--resources", str(scratch),
             "--control-socket", str(scratch / "engine.json"), "--dedicated", "--nogui", "--initSettings"],
            cwd=scratch, env=env, check=True, timeout=30,
        )
        if not (scratch / "server.properties").is_file() or not (scratch / "eula.txt").is_file():
            raise SystemExit("HorizonsX did not initialize dedicated server settings")

        (package / "SOURCE.txt").write_text(
            f"HorizonsX {MANIFEST['release']}\nhttps://github.com/{MANIFEST['repository']}/tree/"
            f"{MANIFEST['revision']}/horizonsx\n", encoding="utf-8",
        )
        package.rename(destination)
        if compiled:
            # The launcher embeds the digest of the exact signed binary it ships.
            Path(__file__).with_name("engine.json").write_text(
                json.dumps(MANIFEST, indent=2) + "\n", encoding="utf-8",
            )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("platform", choices=[*MANIFEST["platforms"], *NATIVE])
    cli.add_argument("destination", type=Path)
    cli.add_argument("--source", type=Path)
    args = cli.parse_args()
    bundle(args.platform, args.destination, args.source)
