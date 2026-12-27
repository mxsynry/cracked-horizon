# SPDX-License-Identifier: LGPL-3.0-or-later
"""Adapted from ekaii's Horizon Web tools/browser.py at 10ed8d0864.
The local player packs only an explicitly selected resource tree into a temporary directory.
"""
import filecmp
import hashlib
import json
from pathlib import Path
import tempfile

SITE: Path

# Top-level outputs of horizon-prepare. Keep unrelated JSON files out of the browser.
TABLES = frozenset("""
    horizon-resources.json pack.png attributes.json block-behaviours.json
    block-properties.nbt block-tags.json block_flags.json cached-collision.nbt
    cached-support.nbt command-registries.json commands.json creative-inventory.json
    damage-catalog.json damage-tags.json damage-types.json datafix-tables.json
    entity-models.json entity-types.json facts.json gameplay-facts.json items.json
    landing-definitions.json mob-data.json model-states.json movement-properties.nbt
    occlusion.nbt placement-definitions.json player-float-ids.json presets.json
    registries.json render-definitions.json structure-blocks.json survival-classes.json
    survival-extra-definitions.json survival-placement-classes.json survival-rules.json
    survival-support-tags.json
""".split())


def files(root, version=None):
    # Never package a game directory, account data, logs, jars or native caches.
    if (
        not (root / "horizon-resources.json").is_file()
        or (root / "horizon-resources.json").is_symlink()
        or (root / "assets").is_symlink()
        or not (root / "assets").is_dir()
    ):
        raise SystemExit(f"Expected prepared Horizon resources in {root}")
    if version is not None:
        manifest = json.loads((root / "horizon-resources.json").read_bytes())
        if manifest.get("minecraft") != version:
            raise SystemExit(f"Choose Horizon resources prepared for Minecraft {version}.")
    for path in sorted(root.iterdir()):
        if path.is_symlink():
            continue
        if path.is_file() and path.name in TABLES:
            yield path
        elif path.name in {"assets", "data", "worldgen", "biome-parameters"}:
            for item in sorted(path.rglob("*")):
                if item.is_file() and not item.is_symlink():
                    yield item


def replace_asset(source, destination):
    # Unchanged builds keep their Last-Modified validators and compressed
    # copies, even if only one optional language or sound group changed.
    if destination.is_file() and filecmp.cmp(source, destination, shallow=False):
        return
    # Do not let ServeDir send a compressed copy from an older build.
    for suffix in (".br", ".gz"):
        Path(str(destination) + suffix).unlink(missing_ok=True)
    source.replace(destination)


def optional_asset(name, size):
    # Keep English, UI and common player sounds in the startup pack. The
    # client lists other languages by metadata and decodes sounds on workers.
    if name.startswith("assets/minecraft/lang/"):
        return name.endswith(".json") and not name.endswith(
            ("/en_us.json", "/deprecated.json")
        )
    return name.endswith(".ogg") and (
        size >= 512 * 1024
        or name.startswith(
            (
                "assets/minecraft/sounds/ambient/",
                "assets/minecraft/sounds/block/",
                "assets/minecraft/sounds/mob/",
            )
        )
    )


def media_pack(group):
    # Adjacent sound variants share a download. A language or a large music
    # track gets its own file. The digest allows independent HTTP caching.
    data = b"".join(path.read_bytes() for path, _, _ in group)
    extension = ".json" if group[0][0].suffix == ".json" else ".bin"
    name = hashlib.sha256(data).hexdigest() + extension
    dest = SITE / "media" / name
    if not dest.is_file() or dest.stat().st_size != len(data):
        with tempfile.TemporaryDirectory(dir=SITE.parent) as temp:
            staged = Path(temp) / name
            staged.write_bytes(data)
            replace_asset(staged, dest)
    return name, len(data), [(name, size) for _, name, size in group]


# Flags the game reads as false when a state doesn't have them.
FACT_FLAGS = (
    "dynamic_light skylight_down shape_occlusion can_occlude solid_render requires_tool "
    "replaceable random_ticks block_entity liquid ignited_by_lava no_destroy_overlay "
    "full_collision offset"
).split()


def compact_facts(path):
    """gameplay-facts.json with each repeated shape and sound written once.

    Most of its 53 MiB repeats a few hundred values. The game reads it several
    times while it starts, and a browser never gets that memory back.
    crates/horizon-world/src/gameplay_facts.rs puts the values back.
    """
    facts = json.loads(path.read_bytes())
    shapes, sounds = {}, {}

    def shared(table, value):
        return table.setdefault(json.dumps(value, separators=(",", ":")), len(table))

    for state in facts["states"]:
        for key in ("outline", "outline_edges"):
            if key in state:
                state[key] = shared(shapes, state[key])
        if "sound" in state:
            state["shared_sound"] = shared(sounds, state.pop("sound"))
        for key in FACT_FLAGS:
            if state.get(key) is False:
                del state[key]
    encoded = json.dumps(facts, separators=(",", ":"))
    tables = f'"shared_shapes":[{",".join(shapes)}],"shared_sounds":[{",".join(sounds)}]'
    dest = SITE.parent / "browser-gameplay-facts.json"
    dest.write_text("{" + tables + "," + encoded[1:])
    return dest


def pack_chunks(paths):
    for path in paths:
        with path.open("rb") as source:
            while chunk := source.read(256 * 1024):
                yield chunk


def pack(root, version=None):
    paths, index = [], []
    binary = SITE / "resources.bin"
    manifest = SITE / "resources.json"
    (SITE / "media").mkdir(exist_ok=True)
    group, grouped = [], 0
    for path in files(root, version):
        name = path.relative_to(root).as_posix()
        if name == "gameplay-facts.json":
            path = compact_facts(path)
        size = path.stat().st_size
        if not optional_asset(name, size):
            paths.append(path)
            index.append((name, size))
            continue
        if group and (
            grouped + size > 512 * 1024
            or path.parent != group[0][0].parent
            or path.suffix == ".json"
        ):
            index.append(media_pack(group))
            group, grouped = [], 0
        group.append((path, name, size))
        grouped += size
    if group:
        index.append(media_pack(group))
    # --resources may select an older tree with identical file names and
    # sizes. Compare the bytes before deciding to reuse a compressed pack.
    unchanged = False
    if binary.is_file():
        with binary.open("rb") as current:
            unchanged = all(
                current.read(len(chunk)) == chunk for chunk in pack_chunks(paths)
            ) and not current.read(1)
    encoded = json.dumps(index, separators=(",", ":")).encode()
    if unchanged and manifest.is_file() and manifest.read_bytes() == encoded:
        return
    # The manifest is the completion marker. Don't expose a partial pack.
    with tempfile.TemporaryDirectory(dir=SITE.parent) as temp:
        if not unchanged:
            staged = Path(temp) / binary.name
            with staged.open("wb") as out:
                out.writelines(pack_chunks(paths))
            replace_asset(staged, binary)
        staged = Path(temp) / manifest.name
        staged.write_bytes(encoded)
        replace_asset(staged, manifest)
    print(
        f"Packed {len(paths):,} resources ({binary.stat().st_size / 2**20:.1f} MiB), {len(index) - len(paths)} optional downloads"
    )
