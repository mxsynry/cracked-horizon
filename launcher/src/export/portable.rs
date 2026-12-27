//! Portable client and server archives. A server import only restores data to a new directory.
use super::{Format, GAME};
use horizon_port_pack::zip_intake::{self, Archive};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::{write::SimpleFileOptions, ZipWriter};

const MARKER: &str = "fola.instance.json";
const SETTINGS: &str = "server/server.toml";
const MAX_METADATA: u64 = 256 * 1024;
const MODS: &[&str] = &[
    "mods",
    "horizon-mods",
    "plugins",
    "resourcepacks",
    "datapacks",
];

fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub(super) fn component(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.chars().any(char::is_control)
}

pub(super) fn publish(
    out: &Path,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(message)?;
    let mut part = tempfile::NamedTempFile::new_in(parent).map_err(message)?;
    write(part.as_file_mut())?;
    part.as_file().sync_all().map_err(message)?;
    part.persist_noclobber(out)
        .map_err(|e| format!("{}: {}", out.display(), e.error))?;
    Ok(())
}

fn engine(format: Format) -> &'static str {
    if format == Format::Sfmc {
        "sunrise"
    } else {
        "horizon"
    }
}

pub(super) fn marker(
    zip: &mut ZipWriter<&mut File>,
    name: &str,
    format: Format,
    kind: &str,
) -> Result<(), String> {
    zip.start_file(MARKER, SimpleFileOptions::default())
        .map_err(message)?;
    serde_json::to_writer_pretty(
        zip,
        &json!({
            "format_version": 1, "engine": engine(format), "kind": kind, "name": name,
            "game_version": GAME, "loader": "vanilla", "loader_version": "", "prepared": false
        }),
    )
    .map_err(message)
}

fn metadata(zip: &mut Archive<File>, name: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    zip.by_name(name)
        .map_err(message)?
        .take(MAX_METADATA + 1)
        .read_to_end(&mut bytes)
        .map_err(message)?;
    if bytes.len() as u64 > MAX_METADATA {
        return Err(format!("{name} is too large."));
    }
    String::from_utf8(bytes).map_err(message)
}

/// Map FolaMC's bundled Java metadata to the loader selection already used by Modrinth imports.
/// Do not accept an executable, runtime path, launch arguments or install state from a pack.
pub(crate) fn java_index(zip: &mut Archive<File>) -> Result<Option<Value>, String> {
    let cfg: Value = serde_json::from_str(&metadata(zip, MARKER)?).map_err(message)?;
    if cfg["engine"] != "java" {
        return Ok(None);
    }
    if cfg["format_version"].as_u64().unwrap_or(1) != 1 {
        return Err("Unsupported FolaMC version.".into());
    }
    let mut deps = json!({"minecraft":cfg["game_version"]});
    let loader = cfg["loader"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let key = match loader.as_str() {
        "fabric" => "fabric-loader",
        "quilt" => "quilt-loader",
        "forge" | "neoforge" => &loader,
        "vanilla" | "" => "",
        _ => return Err(format!("Unsupported Java loader {loader}.")),
    };
    if !key.is_empty() {
        deps[key] = cfg["loader_version"].clone();
    }
    Ok(Some(
        json!({"name":cfg["name"], "dependencies":deps, "files":[]}),
    ))
}

pub(crate) fn inspect(
    zip: &mut Archive<File>,
    extension: &str,
    kind: &str,
) -> Result<String, String> {
    let info: Value = serde_json::from_str(&metadata(zip, MARKER)?).map_err(message)?;
    let expected = match extension {
        "hfmc" => "horizon",
        "sfmc" => "sunrise",
        "fmczip" if kind == "client" => "horizon",
        _ => return Err("Choose a .hfmc or .sfmc archive.".into()),
    };
    if info["format_version"] != 1 || info["engine"] != expected {
        return Err(format!("Expected a version 1 {expected} archive."));
    }
    if info["kind"] != kind {
        return Err("Use instance import for clients or servers import for servers.".into());
    }
    let name = info["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or("The archive has no name.")?;
    let prefix = if kind == "server" {
        "server/"
    } else {
        "minecraft/"
    };
    let mut unique = std::collections::HashSet::new();
    for path in zip.file_names() {
        let path = path.map_err(message)?;
        if path != MARKER && (!path.starts_with(prefix) || !path.split('/').all(component)) {
            return Err(format!("Unexpected path {path} in {kind} archive."));
        }
        if !unique.insert(path.to_lowercase()) {
            return Err(format!("Duplicate archive path {path}."));
        }
    }
    if unique.len() < 2 {
        return Err("Empty archive.".into());
    }
    Ok(name.to_owned())
}

// Exclude engine paths, hooks, player lists, bind addresses, RCON and control credentials.
// The destination always starts with its own local network and authentication defaults.
fn settings(text: &str) -> Result<(String, String), String> {
    let source: toml::Table = toml::from_str(text).map_err(message)?;
    let world = source
        .get("world")
        .and_then(|w| w.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("world");
    if !component(world)
        || world.starts_with('.')
        || matches!(
            world.to_ascii_lowercase().as_str(),
            "backups"
                | "server-runtime"
                | "game-files"
                | "logs"
                | "resources"
                | "accounts"
                | "config"
        )
    {
        return Err("Choose a world folder inside the server.".into());
    }
    let mut output = toml::Table::new();
    for (section, fields) in [
        (
            "server",
            &[
                "motd",
                "max_players",
                "view_distance",
                "simulation_distance",
            ][..],
        ),
        (
            "world",
            &[
                "seed",
                "game_mode",
                "difficulty",
                "hardcore",
                "level_type",
                "generate_structures",
                "generator_settings",
            ][..],
        ),
    ] {
        let mut safe = toml::Table::new();
        for key in fields {
            if let Some(value) = source.get(section).and_then(|s| s.get(*key)) {
                if value.is_table() || value.is_array() {
                    return Err(format!("Invalid {section}.{key}."));
                }
                safe.insert((*key).into(), value.clone());
            }
        }
        if section == "world" {
            safe.insert("name".into(), "world".into());
        }
        output.insert(section.into(), toml::Value::Table(safe));
    }
    Ok((
        world.to_string(),
        toml::to_string_pretty(&output).map_err(message)?,
    ))
}

fn server_path(path: &str) -> bool {
    let Some((folder, rest)) = path.split_once('/') else {
        return path == "horizon-mods.txt";
    };
    if !path.split('/').all(|c| component(c) && !c.starts_with('.')) {
        return false;
    }
    if folder == "world" {
        return !super::PER_PLAYER.contains(&rest.split('/').next().unwrap_or(""));
    }
    MODS.contains(&folder)
        && matches!(
            Path::new(rest).extension().and_then(|x| x.to_str()),
            Some("hmod" | "jar" | "zip" | "wasm" | "hpack" | "disabled")
        )
}

fn world_files(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    if dir.is_symlink() {
        return Err(format!("Refusing linked folder {}.", dir.display()));
    }
    if !dir.try_exists().map_err(message)? {
        return Ok(());
    }
    for item in fs::read_dir(dir).map_err(message)? {
        let item = item.map_err(message)?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| "Invalid file name.")?;
        if !component(&name)
            || name.starts_with('.')
            || (prefix == "world" && super::PER_PLAYER.contains(&name.as_str()))
        {
            continue;
        }
        let path = format!("{prefix}/{name}");
        let ty = item.file_type().map_err(message)?;
        if ty.is_dir() {
            world_files(&item.path(), &path, files)?;
        } else if ty.is_file() && server_path(&path) {
            files.push((path, item.path()));
        }
    }
    Ok(())
}

pub fn export_server(
    entry: &crate::servers::Entry,
    format: Format,
    out: &Path,
) -> Result<(), String> {
    if entry.host.is_some() || !matches!(format, Format::Hfmc | Format::Sfmc) {
        return Err("Select a local server and .hfmc or .sfmc.".into());
    }
    let root = &entry.dir;
    let state = root.join(".horizon");
    let config = root.join("server.toml");
    if root.is_symlink()
        || config.is_symlink()
        || !config.is_file()
        || state.is_symlink()
        || state.join("lock").is_symlink()
    {
        return Err("Choose an unlinked Horizon server folder.".into());
    }
    fs::create_dir_all(&state).map_err(message)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state.join("lock"))
        .map_err(message)?;
    lock.try_lock()
        .map_err(|_| "Stop the server before exporting it.")?;
    let (world, safe) = settings(&fs::read_to_string(config).map_err(message)?)?;
    let mut files = Vec::new();
    world_files(&root.join(world), "world", &mut files)?;
    for folder in MODS {
        world_files(&root.join(folder), folder, &mut files)?;
    }
    let enabled = root.join("horizon-mods.txt");
    if enabled.is_file() && !enabled.is_symlink() {
        files.push(("horizon-mods.txt".into(), enabled));
    }
    files.sort();
    publish(out, |file| {
        let mut zip = ZipWriter::new(file);
        zip.start_file(SETTINGS, SimpleFileOptions::default())
            .map_err(message)?;
        zip.write_all(safe.as_bytes()).map_err(message)?;
        marker(&mut zip, &entry.name, format, "server")?;
        for (path, file) in files {
            let options = SimpleFileOptions::default()
                .large_file(file.metadata().map_err(message)?.len() >= u32::MAX as u64);
            zip.start_file(format!("server/{path}"), options)
                .map_err(message)?;
            if matches!(path.as_str(), "world/level.dat" | "world/level.dat_old") {
                zip.write_all(&super::shareable_level(&file)?)
                    .map_err(message)?;
            } else {
                std::io::copy(&mut File::open(file).map_err(message)?, &mut zip)
                    .map_err(message)?;
            }
        }
        zip.finish().map_err(message)?;
        Ok(())
    })
}

pub fn restore_copy(file: &Path) -> Result<PathBuf, String> {
    let parent = crate::backend::data_dir().join("server-imports");
    fs::create_dir_all(&parent).map_err(message)?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let base = format!("server-{}", crate::modpacks::slug(&stem));
    let destination = (1..=10000)
        .map(|i| {
            if i == 1 {
                parent.join(&base)
            } else {
                parent.join(format!("{base}-{i}"))
            }
        })
        .find(|dir| !dir.exists())
        .ok_or("No available server folder name.")?;
    import_server(file, &destination)?;
    Ok(destination)
}

pub fn import_server(file: &Path, out: &Path) -> Result<String, String> {
    let ext = file
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut zip = zip_intake::open(File::open(file).map_err(message)?).map_err(message)?;
    let name = inspect(&mut zip, &ext, "server")?;
    let (_, config) = settings(&metadata(&mut zip, SETTINGS)?)?;
    fs::create_dir(out).map_err(|e| format!("Choose a new server folder: {e}"))?;
    let result = (|| -> Result<(), String> {
        fs::write(out.join("server.toml"), config).map_err(message)?;
        let mut room = crate::import::MAX_IMPORT;
        for i in 0..zip.len() {
            let mut item = zip.by_index(i).map_err(message)?;
            let path = item.name().map_err(message)?.into_owned();
            if path == SETTINGS || path == MARKER {
                continue;
            }
            let relative = path
                .strip_prefix("server/")
                .filter(|rel| server_path(rel))
                .ok_or_else(|| format!("Unexpected server file {path}."))?;
            let destination = out.join(relative);
            fs::create_dir_all(destination.parent().ok_or("Invalid path.")?).map_err(message)?;
            let mut output = File::create_new(destination).map_err(message)?;
            let size =
                std::io::copy(&mut (&mut item).take(room + 1), &mut output).map_err(message)?;
            room = room
                .checked_sub(size)
                .ok_or("Server exceeds the import limit.")?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_dir_all(out);
        return Err(error);
    }
    Ok(name)
}
