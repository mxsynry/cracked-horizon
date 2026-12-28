//! Portable native client instances. All platforms use the same archive layout.
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

#[path = "zip_intake/mod.rs"]
mod zip_intake;

const MARKER: &str = "fola.instance.json";
const LABEL: &str = ".horizon-profile";
const FRIENDS: &str = "horizon-friends.json";
const LIMIT: u64 = 8 << 30;
const METADATA_LIMIT: u64 = 256 << 10;
const NATIVE_VERSION: &str = "26.3";

/// Profile 0 is the legacy game folder. Positive IDs use the existing mobile layout.
pub fn profile_path(root: &Path, id: u32) -> PathBuf {
    if id == 0 {
        root.to_owned()
    } else {
        root.join("profiles").join(format!("profile-{id}"))
    }
}

pub fn profiles(root: &Path) -> Vec<(u32, String)> {
    let mut list = Vec::new();
    if let Ok(folders) = fs::read_dir(root.join("profiles")) {
        for folder in folders.flatten() {
            let Some(id) = folder.file_name().to_str().and_then(profile_id) else {
                continue;
            };
            if folder.file_type().is_ok_and(|kind| kind.is_dir()) {
                let label = read_text(&folder.path().join(LABEL), 512)
                    .ok()
                    .and_then(|text| title(&text))
                    .unwrap_or_else(|| format!("Profile {}", u64::from(id) + 1));
                list.push((id, label));
            }
        }
    }
    list.sort_by_key(|(id, _)| *id);
    list
}

fn profile_id(part: &str) -> Option<u32> {
    let id: u32 = part.strip_prefix("profile-")?.parse().ok()?;
    ((1..10000).contains(&id) && format!("profile-{id}") == part).then_some(id)
}

fn title(raw: &str) -> Option<String> {
    let name: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    (!name.is_empty()).then_some(name)
}

fn portable_component(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !part.is_empty()
        && part.len() <= 200
        && !part.starts_with('.')
        && !part.ends_with(['.', ' '])
        && !part
            .chars()
            .any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
        && !matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

fn checked_path(name: &str) -> bool {
    name.len() <= 1024 && name.split('/').all(portable_component)
}

fn leaf(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|&c| !c.is_control() && !"/\\:*?\"<>|".contains(c))
        .take(48)
        .collect();
    let name = name.trim_matches([' ', '.']);
    if portable_component(name) {
        name.to_owned()
    } else {
        "World".into()
    }
}

fn read_text(path: &Path, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File is too large",
        ));
    }
    Ok(text)
}

fn source_name(filename: &str) -> String {
    Path::new(filename)
        .file_stem()
        .and_then(|name| name.to_str())
        .and_then(title)
        .unwrap_or_else(|| "Imported instance".into())
}

fn profile_file(relative: &str) -> bool {
    if !checked_path(relative) {
        return false;
    }
    match relative.split_once('/') {
        // Launcher identity, credentials and enabled native code never transfer automatically.
        None => matches!(
            relative,
            "options.txt"
                | "horizon-graphics.txt"
                | "horizon-controller.txt"
                | "servers.dat"
                | FRIENDS
        ),
        Some(("saves" | "resourcepacks" | "shaderpacks" | "datapacks", rest)) => !rest
            .split('/')
            .any(|part| part.eq_ignore_ascii_case("session.lock")),
        _ => false,
    }
}

fn world_folder(name: &str) -> Option<&str> {
    let (prefix, file) = name.rsplit_once('/').unwrap_or(("", name));
    (file == "level.dat" && (prefix.is_empty() || !prefix.contains('/'))).then_some(prefix)
}

#[derive(Debug)]
pub struct Imported {
    pub id: u32,
    pub title: String,
    pub worlds: usize,
    pub packs: usize,
    pub omitted: usize,
}

impl Imported {
    pub fn message(&self) -> String {
        let found = format!(
            "Imported {} with {} world(s) and {} pack file(s). Select it from the profile picker.",
            self.title, self.worlds, self.packs
        );
        if self.omitted > 0 {
            format!(
                "{found} {} item(s) need a separate install, such as linked downloads or code mods.",
                self.omitted
            )
        } else {
            found
        }
    }
}

struct Staging(PathBuf);

impl Staging {
    fn in_directory(root: &Path) -> io::Result<Self> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        for _ in 0..100 {
            let path = root.join(format!(
                ".transfer-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("Could not create a transfer folder"))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Fallible<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn metadata<R: Read + Seek>(
    zip: &mut zip_intake::Archive<R>,
    name: &str,
) -> Fallible<Option<Value>> {
    let Some(index) = zip.index_for_name(name) else {
        return Ok(None);
    };
    let mut body = Vec::new();
    zip.by_index(index)?
        .take(METADATA_LIMIT + 1)
        .read_to_end(&mut body)?;
    if body.len() as u64 > METADATA_LIMIT {
        return Err("Archive metadata is too large.".into());
    }
    let value: Value = serde_json::from_slice(&body)?;
    if !value.is_object() {
        return Err("Archive metadata is invalid.".into());
    }
    Ok(Some(value))
}

/// Stage a new profile. A failed or cancelled import leaves the existing library intact.
pub fn import_instance<R: Read + Seek>(
    input: R,
    filename: &str,
    root: &Path,
    cancelled: impl Fn() -> bool,
) -> Fallible<Imported> {
    let mut archive = zip_intake::open(input)?;
    let marker = metadata(&mut archive, MARKER)?;
    let index = match metadata(&mut archive, "modrinth.index.json")? {
        Some(index) => Some(index),
        None => metadata(&mut archive, "fmcpack.index.json")?,
    };
    if let Some(info) = marker.as_ref() {
        if info["kind"] == "server" {
            return Err("This is a server backup. Open it in desktop HorizonX.".into());
        }
        if info["engine"] == "java" {
            return Err("This is a Java instance. Open it in a Java launcher.".into());
        }
        if !matches!(info["engine"].as_str(), Some("horizon" | "sunrise"))
            || info["format_version"] != 1
            || !matches!(info["kind"].as_str(), None | Some("client"))
        {
            return Err("This native instance format is unsupported.".into());
        }
        if info["game_version"]
            .as_str()
            .is_some_and(|version| version != NATIVE_VERSION)
        {
            return Err(format!("This build opens native Minecraft {NATIVE_VERSION} instances. The archive targets {}.", info["game_version"].as_str().unwrap_or_default()).into());
        }
    }
    if index.as_ref().is_some_and(|v| {
        v["dependencies"]
            .as_object()
            .is_some_and(|deps| deps.keys().any(|key| key != "minecraft"))
    }) {
        return Err("This modpack needs a Java mod loader. Open it in the Java companion.".into());
    }
    if index.as_ref().is_some_and(|v| {
        v["dependencies"]["minecraft"]
            .as_str()
            .is_some_and(|version| version != NATIVE_VERSION)
    }) {
        return Err(format!(
            "This content pack needs a different game version. Horizon is on {NATIVE_VERSION}."
        )
        .into());
    }
    let name = marker
        .as_ref()
        .and_then(|v| v["name"].as_str())
        .or_else(|| index.as_ref().and_then(|v| v["name"].as_str()))
        .and_then(title)
        .unwrap_or_else(|| source_name(filename));
    let entries = archive.file_names().collect::<Result<Vec<_>, _>>()?;
    let single_world = if marker.is_none() && index.is_none() {
        let candidates: Vec<_> = entries
            .iter()
            .filter_map(|path| world_folder(path))
            .collect();
        match candidates.as_slice() {
            [folder] => Some((
                (*folder).to_owned(),
                leaf(if folder.is_empty() { &name } else { folder }),
            )),
            _ => None,
        }
    } else {
        None
    };

    let parent = root.join("profiles");
    fs::create_dir_all(&parent)?;
    if !fs::symlink_metadata(&parent)?.is_dir() {
        return Err("The profiles folder is unavailable.".into());
    }
    let stage = Staging::in_directory(&parent)?;
    let mut declared = 0u64;
    let mut paths = HashSet::new();
    let mut worlds = HashSet::new();
    let mut packs = 0;
    let mut omitted = index
        .as_ref()
        .and_then(|v| v["files"].as_array())
        .map_or(0, Vec::len);
    for at in 0..archive.len() {
        if cancelled() {
            return Err("Import cancelled.".into());
        }
        let mut entry = archive.by_index(at)?;
        let original = entry.name()?.trim_end_matches('/').to_owned();
        if [MARKER, "modrinth.index.json", "fmcpack.index.json"].contains(&original.as_str()) {
            continue;
        }
        if original.starts_with("__MACOSX/")
            || original
                .rsplit('/')
                .next()
                .is_some_and(|name| matches!(name, ".DS_Store" | "Thumbs.db"))
        {
            continue;
        }
        if !checked_path(&original) || entry.is_symlink() {
            return Err("The archive contains an unsafe file path.".into());
        }
        if entry.is_dir() {
            continue;
        }
        let relative = if let Some((prefix, world)) = &single_world {
            let relative = if prefix.is_empty() {
                Some(original.as_str())
            } else {
                original
                    .strip_prefix(prefix.as_str())
                    .and_then(|part| part.strip_prefix('/'))
            };
            relative.map(|relative| format!("saves/{world}/{relative}"))
        } else if index.is_some() {
            original
                .strip_prefix("overrides/")
                .or_else(|| original.strip_prefix("client-overrides/"))
                .map(str::to_owned)
        } else {
            Some(
                original
                    .strip_prefix("minecraft/")
                    .unwrap_or(&original)
                    .to_owned(),
            )
        };
        let Some(relative) = relative.filter(|path| profile_file(path)) else {
            // session.lock marks a live save and has no meaning on the receiving device.
            if !original.ends_with("/session.lock") && original != "session.lock" {
                omitted += 1;
            }
            continue;
        };
        if !paths.insert(relative.to_lowercase()) {
            return Err("The archive contains two files for the same path.".into());
        }
        declared = declared
            .checked_add(entry.size())
            .filter(|size| *size <= LIMIT)
            .ok_or("The restored instance exceeds the 8 GiB limit.")?;
        if let Some(world) = relative
            .strip_prefix("saves/")
            .and_then(|rest| rest.strip_suffix("/level.dat"))
        {
            worlds.insert(world.to_owned());
        }
        if ["resourcepacks/", "shaderpacks/", "datapacks/"]
            .iter()
            .any(|start| relative.starts_with(start))
        {
            packs += 1;
        }
        let path = stage.0.join(relative);
        fs::create_dir_all(path.parent().ok_or("Invalid transfer path.")?)?;
        let mut target = OpenOptions::new().create_new(true).write(true).open(path)?;
        let expected = entry.size();
        if copy(&mut entry, &mut target, expected, &cancelled)? != expected {
            return Err("An archive entry did not match its recorded size.".into());
        }
    }
    if paths.is_empty() {
        return Err("No compatible worlds, settings or packs were found in this archive.".into());
    }
    fs::write(stage.0.join(LABEL), &name)?;
    // Serialize allocation across simultaneous imports. Existing profile folders are immutable here.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(".transfer.lock"))?;
    lock.lock()?;
    if cancelled() {
        return Err("Import cancelled.".into());
    }
    let id = (1..10000)
        .find(|id| {
            fs::symlink_metadata(profile_path(root, *id))
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        })
        .ok_or("No free profile slot is available.")?;
    fs::rename(&stage.0, profile_path(root, id))?;
    Ok(Imported {
        id,
        title: name,
        worlds: worlds.len(),
        packs,
        omitted,
    })
}

#[cfg(any(target_os = "android", test))]
pub fn import_document(
    mut input: impl Read,
    filename: &str,
    root: &Path,
    cancelled: impl Fn() -> bool,
) -> Fallible<Imported> {
    let stage = Staging::in_directory(root)?;
    let raw = stage.0.join("input");
    let mut file = OpenOptions::new().create_new(true).write(true).open(&raw)?;
    copy(&mut input, &mut file, LIMIT, &cancelled)?;
    drop(file);
    import_instance(File::open(raw)?, filename, root, cancelled)
}

fn copy(
    source: &mut impl Read,
    out: &mut impl Write,
    limit: u64,
    cancelled: &impl Fn() -> bool,
) -> io::Result<u64> {
    let mut buf = [0; 128 << 10];
    let mut n = 0u64;
    loop {
        if cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Transfer cancelled.",
            ));
        }
        let amount = source.read(&mut buf)?;
        if amount == 0 {
            return Ok(n);
        }
        n += amount as u64;
        if n > limit {
            return Err(io::Error::other("Transfer exceeded its size limit."));
        }
        out.write_all(&buf[..amount])?;
    }
}

fn append(
    zip: &mut ZipWriter<&mut File>,
    root: &Path,
    relative: &str,
    remaining: &mut u64,
    cancelled: &impl Fn() -> bool,
) -> Fallible<()> {
    if !profile_file(relative)
        && !matches!(
            relative,
            "saves" | "resourcepacks" | "shaderpacks" | "datapacks"
        )
    {
        return Ok(());
    }
    if cancelled() {
        return Err("Export cancelled.".into());
    }
    let path = root.join(relative);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if metadata.is_dir() {
        let mut children = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
        children.sort_by_key(|child| child.file_name());
        for child in children {
            if let Some(name) = child
                .file_name()
                .to_str()
                .filter(|name| portable_component(name))
            {
                append(
                    zip,
                    root,
                    &format!("{relative}/{name}"),
                    remaining,
                    cancelled,
                )?;
            }
        }
    } else if metadata.is_file() {
        let size = metadata.len();
        *remaining = remaining
            .checked_sub(size)
            .ok_or("This backup exceeds the 8 GiB limit.")?;
        let mut file = File::open(path)?;
        zip.start_file(
            format!("minecraft/{relative}"),
            SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .large_file(size >= u32::MAX as u64),
        )?;
        if copy(&mut file, zip, size, cancelled)? != size {
            return Err("A file changed during the backup. Close the world and try again.".into());
        }
    }
    Ok(())
}

/// A private backup keeps player records. Identity, logs, credentials, and executable mods stay out.
pub fn export_instance(
    profile: &Path,
    name: &str,
    dest: &Path,
    cancelled: impl Fn() -> bool,
) -> Fallible<()> {
    let mut world_locks = Vec::new();
    let saves = profile.join("saves");
    if fs::symlink_metadata(&saves).is_ok_and(|metadata| metadata.is_dir()) {
        for world in fs::read_dir(saves)? {
            let world = world?;
            if !world.file_type()?.is_dir() {
                continue;
            }
            let path = world.path().join("session.lock");
            if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
                let lock = OpenOptions::new().read(true).write(true).open(path)?;
                lock.try_lock()
                    .map_err(|_| "Close the active world before backing it up.")?;
                world_locks.push(lock);
            }
        }
    }
    let out = dest.parent().ok_or("Choose a backup folder.")?;
    fs::create_dir_all(out)?;
    let stage = Staging::in_directory(out)?;
    let temp = stage.0.join("backup");
    {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        let mut zip = ZipWriter::new(&mut file);
        let engine = if dest
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sfmc"))
        {
            "sunrise"
        } else {
            "horizon"
        };
        zip.start_file(MARKER, SimpleFileOptions::default())?;
        serde_json::to_writer(
            &mut zip,
            &json!({
                "format_version": 1, "kind": "client", "engine": engine,
                "game_version": NATIVE_VERSION, "name": title(name).unwrap_or_else(|| "Horizon backup".into()),
                "loader": "vanilla", "loader_version": "", "prepared": false,
            }),
        )?;
        let mut remaining = LIMIT;
        for relative in [
            "saves",
            "resourcepacks",
            "shaderpacks",
            "datapacks",
            "options.txt",
            "horizon-graphics.txt",
            "horizon-controller.txt",
            "servers.dat",
            FRIENDS,
        ] {
            append(&mut zip, profile, relative, &mut remaining, &cancelled)?;
        }
        zip.finish()?;
        if remaining == LIMIT {
            return Err("This profile has no worlds, packs or settings to back up yet.".into());
        }
        file.sync_all()?;
    }
    if cancelled() {
        return Err("Backup cancelled.".into());
    }
    // Some Android shared-storage filesystems do not implement hard links. Claim the file
    // with exclusive creation before renaming the complete archive on those devices.
    if let Err(error) = fs::hard_link(&temp, dest) {
        if !matches!(
            error.kind(),
            io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
        ) {
            return Err(error.into());
        }
        drop(OpenOptions::new().write(true).create_new(true).open(dest)?);
        if let Err(error) = fs::rename(&temp, dest) {
            let _ = fs::remove_file(dest);
            return Err(error.into());
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Friend {
    pub name: String,
    pub address: String,
}

pub fn valid_address(address: &str) -> bool {
    address.len() <= 253
        && !address.starts_with('-')
        && address
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:-_[]".contains(&b))
}

pub fn friends(profile: &Path) -> Fallible<Vec<Friend>> {
    let text = match read_text(&profile.join(FRIENDS), 128 << 10) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let records = serde_json::from_str::<Vec<Value>>(&text)?;
    if records.len() > 128 {
        return Err("This profile has too many saved friends.".into());
    }
    records
        .into_iter()
        .map(|record| {
            let name = record["name"]
                .as_str()
                .ok_or("Invalid saved friend name.")?;
            let address = record["address"]
                .as_str()
                .ok_or("Invalid saved server address.")?;
            friend_record(name, address)
        })
        .collect()
}

fn friend_record(name: &str, address: &str) -> Fallible<Friend> {
    let name = name.trim();
    let address = address.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("Enter a name of up to 40 characters.".into());
    }
    if !valid_address(address) {
        return Err("Enter a hostname or IP, with :port if needed.".into());
    }
    Ok(Friend {
        name: name.into(),
        address: address.into(),
    })
}

fn write_friends(profile: &Path, friends: Vec<Friend>) -> Fallible<()> {
    fs::create_dir_all(profile)?;
    let stage = Staging::in_directory(profile)?;
    let records: Vec<_> = friends
        .into_iter()
        .map(|friend| {
            json!({
                "name": friend.name, "address": friend.address,
            })
        })
        .collect();
    let mut output = File::create(stage.0.join(FRIENDS))?;
    serde_json::to_writer_pretty(&mut output, &records)?;
    output.sync_all()?;
    fs::rename(stage.0.join(FRIENDS), profile.join(FRIENDS))?;
    Ok(())
}

pub fn save_friend(profile: &Path, name: &str, address: &str) -> Fallible<()> {
    let friend = friend_record(name, address)?;
    let mut records = friends(profile)?;
    if let Some(previous) = records
        .iter_mut()
        .find(|previous| previous.name.eq_ignore_ascii_case(&friend.name))
    {
        *previous = friend;
    } else {
        if records.len() >= 128 {
            return Err("Remove a saved friend before adding another.".into());
        }
        records.push(friend);
    }
    write_friends(profile, records)
}

pub fn remove_friend(profile: &Path, index: usize) -> Fallible<()> {
    let mut records = friends(profile)?;
    if index >= records.len() {
        return Err("This friend is no longer saved.".into());
    }
    records.remove(index);
    write_friends(profile, records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn fixture(entries: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        let mut file = zip.finish().unwrap();
        file.set_position(0);
        file
    }

    fn put(root: &Path, name: &str, value: &[u8]) {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value).unwrap();
    }

    #[test]
    fn native_round_trip_preserves_player_progress_and_existing_worlds() {
        let folder = Staging::in_directory(&std::env::temp_dir()).unwrap();
        let root = &folder.0;
        let source = root.join("source");
        let receiver = root.join("receiver");
        put(&source, "saves/Meadow/level.dat", b"level");
        put(
            &source,
            "saves/Meadow/playerdata/offline-player.dat",
            b"progress",
        );
        put(&source, "saves/Meadow/session.lock", b"lock");
        put(&source, "resourcepacks/clouds.zip", b"resource pack");
        put(&source, "options.txt", b"renderDistance:10");
        save_friend(&source, "A friend", "example.test:25565").unwrap();
        put(&source, "accounts.json", b"private");
        put(&source, "mods/settings.wasm", b"native code");
        put(&receiver, "saves/Meadow/level.dat", b"existing profile");
        put(
            &receiver,
            "profiles/profile-1/saves/other/level.dat",
            b"untouched",
        );

        for (extension, engine) in [("hfmc", "horizon"), ("sfmc", "sunrise")] {
            let backup = root.join(format!("backup.{extension}"));
            export_instance(&source, "The meadow", &backup, || false).unwrap();
            let old_backup = fs::read(&backup).unwrap();
            let mut zip = zip_intake::open(Cursor::new(&old_backup)).unwrap();
            assert_eq!(
                metadata(&mut zip, MARKER).unwrap().unwrap()["engine"],
                engine
            );
            assert!(export_instance(&source, "New name", &backup, || false).is_err());
            assert_eq!(fs::read(&backup).unwrap(), old_backup);
            let new = import_instance(File::open(&backup).unwrap(), "backup", &receiver, || false)
                .unwrap();
            assert_eq!((new.worlds, new.packs, new.omitted), (1, 1, 0));
            assert_eq!(new.title, "The meadow");
            assert!(new.id > 1);
            let profile = profile_path(&receiver, new.id);
            assert_eq!(
                fs::read(profile.join("saves/Meadow/playerdata/offline-player.dat")).unwrap(),
                b"progress"
            );
            assert_eq!(
                fs::read(profile.join("resourcepacks/clouds.zip")).unwrap(),
                b"resource pack"
            );
            assert!(!profile.join("saves/Meadow/session.lock").exists());
            assert!(!profile.join("accounts.json").exists());
            assert!(!profile.join("mods").exists());
            assert_eq!(friends(&profile).unwrap(), friends(&source).unwrap());
            assert_eq!(
                profiles(&receiver).last().unwrap(),
                &(new.id, "The meadow".into())
            );
        }
        assert_eq!(
            fs::read(receiver.join("saves/Meadow/level.dat")).unwrap(),
            b"existing profile"
        );
        assert_eq!(
            fs::read(receiver.join("profiles/profile-1/saves/other/level.dat")).unwrap(),
            b"untouched"
        );
    }

    #[test]
    fn friends_are_local_editable_and_accept_names_without_addresses() {
        let folder = Staging::in_directory(&std::env::temp_dir()).unwrap();
        save_friend(&folder.0, "Jade", "").unwrap();
        save_friend(&folder.0, "jade", "[2001:db8::1]:25565").unwrap();
        assert_eq!(
            friends(&folder.0).unwrap(),
            [Friend {
                name: "jade".into(),
                address: "[2001:db8::1]:25565".into()
            }]
        );
        assert!(save_friend(&folder.0, "jade", "https://example.test").is_err());
        assert!(remove_friend(&folder.0, 1).is_err());
        remove_friend(&folder.0, 0).unwrap();
        assert!(friends(&folder.0).unwrap().is_empty());
    }

    #[test]
    fn imports_world_zip_from_document_stream() {
        let folder = Staging::in_directory(&std::env::temp_dir()).unwrap();
        let zip = fixture(&[
            ("Home/level.dat", b"world"),
            ("Home/region/r.0.0.mca", b"chunks"),
        ]);
        let result = import_document(zip, "home.zip", &folder.0, || false).unwrap();
        assert_eq!(result.worlds, 1);
        assert_eq!(
            fs::read(
                folder
                    .0
                    .join("profiles/profile-1/saves/Home/region/r.0.0.mca")
            )
            .unwrap(),
            b"chunks"
        );
    }

    #[test]
    fn reports_java_or_server_packages_without_creating_profiles() {
        let folder = Staging::in_directory(&std::env::temp_dir()).unwrap();
        for (info, message) in [
            (
                br#"{"format_version":1,"engine":"horizon","kind":"server"}"#.as_slice(),
                "desktop HorizonX",
            ),
            (
                br#"{"format_version":1,"engine":"java","kind":"client"}"#.as_slice(),
                "Java launcher",
            ),
        ] {
            let error =
                import_instance(fixture(&[(MARKER, info)]), "pack.hfmc", &folder.0, || false)
                    .unwrap_err();
            assert!(error.to_string().contains(message));
        }
        assert!(!folder.0.join("profiles").exists());
    }

    #[test]
    fn cancellation_leaves_no_partial_profile_or_backup() {
        let folder = Staging::in_directory(&std::env::temp_dir()).unwrap();
        let zip = fixture(&[("Home/level.dat", b"world")]);
        assert!(import_instance(zip, "home.zip", &folder.0, || true).is_err());
        assert_eq!(fs::read_dir(folder.0.join("profiles")).unwrap().count(), 0);
        put(&folder.0, "options.txt", b"game settings");
        let dest = folder.0.join("backups/cancelled.hfmc");
        assert!(export_instance(&folder.0, "Cancelled", &dest, || true).is_err());
        assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn refuses_to_archive_a_world_while_the_game_owns_its_lock() {
        let folder = Staging::in_directory(&std::env::temp_dir()).unwrap();
        put(&folder.0, "saves/Meadow/level.dat", b"level");
        put(&folder.0, "saves/Meadow/session.lock", b"");
        let lock = File::options()
            .read(true)
            .write(true)
            .open(folder.0.join("saves/Meadow/session.lock"))
            .unwrap();
        lock.lock().unwrap();
        let dest = folder.0.join("backup.hfmc");
        let error = export_instance(&folder.0, "Busy", &dest, || false).unwrap_err();
        assert!(error.to_string().contains("Close the active world"));
        assert!(!dest.exists());
    }
}
