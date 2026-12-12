"""Download the pinned HorizonsX engine and verify every file before packaging."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from urllib.request import urlopen


MANIFEST = json.loads(Path(__file__).with_name("engine.json").read_text(encoding="utf-8"))


def bundle(platform: str, destination: Path) -> None:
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


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("platform", choices=MANIFEST["platforms"])
    cli.add_argument("destination", type=Path)
    args = cli.parse_args()
    bundle(args.platform, args.destination)
