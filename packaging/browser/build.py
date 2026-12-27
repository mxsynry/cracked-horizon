"""Build the pinned WebGPU client without including private resource files."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys

from verify import checksum

REPOSITORY = "https://forgejo.ekaii.fr/exo/horizon-web.git"
REVISION = "10ed8d0864ca10248424fa62606f99757111e430"
HERE = Path(__file__).resolve().parent


def checkout(root):
    if not root.exists():
        subprocess.run(["git", "init", "-q", root], check=True)
        subprocess.run(["git", "-C", root, "fetch", "--depth=1", REPOSITORY, REVISION], check=True)
        subprocess.run(["git", "-C", root, "checkout", "--quiet", "--detach", REVISION], check=True)
    git = ["git", "-C", root]
    if subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip() != REVISION:
        raise SystemExit("Use a new checkout directory for this browser revision.")
    if subprocess.check_output([*git, "status", "--porcelain", "--untracked-files=no"]):
        raise SystemExit("Browser sources have local changes.")


def build(source, out, wasm=None):
    checkout(source)
    sys.path.insert(0, str(source / "tools"))
    import browser
    import web_shell
    if wasm is None:
        wasm = browser.cargo(True)
    with wasm.open("rb") as module:
        if module.read(8) != b"\0asm\x01\0\0\0":
            raise ValueError("Invalid browser WebAssembly module")
    site = out / "site"
    out.mkdir(parents=True, exist_ok=False)
    site.mkdir()
    browser.SITE = site
    browser.install(wasm, release=wasm.stat().st_size > 1 << 20)
    # The base bundler predates the new launcher shell, fonts and offline worker.
    for name in web_shell.TOP:
        if name != "release.json" and not (site / name).exists():
            shutil.copy2(browser.SOURCE / name, site / name)
    for folder in ("icons", "fonts"):
        shutil.copytree(browser.SOURCE / folder, site / folder)
    index = site / "index.html"
    index.write_text(index.read_text(encoding="utf-8").replace("from horizon.ekaii.fr", "from this device"),
                     encoding="utf-8")
    subprocess.run([sys.executable, source / "tools/web_shell.py", site, "--template",
                    browser.SOURCE / "sw.js", "--salt", REVISION], check=True)
    for name in ("launch.py", "resources.py"):
        shutil.copy2(HERE / name, out / name)
    guide = HERE.parents[1] / "docs/horizon-web.md"
    if REVISION not in guide.read_text(encoding="utf-8"):
        raise ValueError("Update the game preparation guide for this browser revision")
    shutil.copy2(guide, out / "Horizon-Web.md")
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.md", "LICENSES/GPL-3.0.txt"):
        shutil.copy2(source / name, out / Path(name).name)
    for name in ("resources.bin", "resources.json", "media", "release.json"):
        if (site / name).exists():
            raise ValueError(f"Unexpected private file in web package: {name}")
    manifest = {"repository": REPOSITORY, "revision": REVISION, "minecraft": browser.lab.VERSION,
                "sha256": {f.relative_to(out).as_posix(): checksum(f)
                           for f in sorted(out.rglob("*")) if f.is_file()}}
    (out / "BUILD.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    build(args.source.resolve(), args.out.resolve())
