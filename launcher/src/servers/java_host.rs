//! Portable Java servers managed from the Host workspace.
#[path = "java_host/catalog.rs"]
mod catalog;
#[path = "java_host/runtime.rs"]
mod runtime;

pub use runtime::{command, snapshot, start, stop, stop_on_quit, Phase, Snapshot};

use crate::i18n::{tr, trf};
use crate::{backend, sources};
use horizon_platform::java_properties::{date_string, now_millis, Properties};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const PROFILE: &str = "horizon-java-server.json";
const JAR: &str = "launch.jar";
const LOCK: &str = ".horizon-java.lock";
const PROPERTIES: &str = "server.properties";
const LOG: &str = "horizon-console.log";
const MIN_RAM: u32 = 512;
const MAX_RAM: u32 = 65536;
static LIST: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Software {
    #[default]
    Vanilla,
    Fabric,
    Paper,
    Local,
}

impl Software {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Fabric => "Fabric",
            Self::Paper => "Paper",
            Self::Local => "Local JAR",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub minecraft: String,
    pub software: Software,
    pub build: String,
    pub java_major: u32,
    java_component: String,
    pub settings: Settings,
    download: catalog::Download,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub dir: PathBuf,
    pub profile: Profile,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub port: u16,
    pub memory_mib: u32,
    pub verified: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            port: 25565,
            memory_mib: 2048,
            verified: true,
        }
    }
}

impl Settings {
    pub fn parse(port: &str, memory: &str, verified: bool) -> Result<Self, String> {
        let port = port
            .trim()
            .parse()
            .ok()
            .filter(|n| *n != 0)
            .ok_or_else(|| tr("Enter a port from 1 to 65535.").to_string())?;
        let memory_mib = memory
            .trim()
            .parse()
            .ok()
            .filter(|n| (MIN_RAM..=MAX_RAM).contains(n))
            .ok_or_else(|| tr("Enter a memory limit from 512 to 65536 MiB.").to_string())?;
        Ok(Self {
            port,
            memory_mib,
            verified,
        })
    }

    fn check(self) -> Result<(), String> {
        Self::parse(
            &self.port.to_string(),
            &self.memory_mib.to_string(),
            self.verified,
        )
        .map(|_| ())
    }
}

pub struct NewServer {
    pub name: String,
    pub minecraft: String,
    pub software: Software,
    pub settings: Settings,
    pub parent: Option<PathBuf>,
    pub local_jar: Option<PathBuf>,
    pub eula: bool,
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn list_file() -> PathBuf {
    backend::data_dir().join("java-server-folders.json")
}

fn read_folders(path: &Path) -> Result<Vec<PathBuf>, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(error),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(error(e)),
    }
}

pub fn list() -> Result<Vec<Entry>, String> {
    read_folders(&list_file()).map(|dirs| {
        dirs.into_iter()
            .filter_map(|dir| read_entry(dir).ok())
            .collect()
    })
}

fn read_entry(dir: PathBuf) -> Result<Entry, String> {
    let file = dir.join(PROFILE);
    let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let profile: Profile = serde_json::from_slice(&bytes).map_err(error)?;
    profile.settings.check()?;
    if profile.software != profile.download.software()
        || !catalog::version(&profile.minecraft)
        || !catalog::version(&profile.java_component)
        || !(1..=100).contains(&profile.java_major)
    {
        return Err(tr("This folder has an invalid Java server profile.").into());
    }
    Ok(Entry { dir, profile })
}

pub fn open(dir: &Path) -> Result<Entry, String> {
    let dir = dir.canonicalize().map_err(error)?;
    let entry = read_entry(dir)?;
    register(&entry.dir)?;
    Ok(entry)
}

fn register(dir: &Path) -> Result<(), String> {
    let _guard = LIST.lock().unwrap();
    let path = list_file();
    let mut folders = read_folders(&path)?;
    if !folders.iter().any(|known| known == dir) {
        folders.push(dir.to_owned());
        sources::write_file(&path, &serde_json::to_vec_pretty(&folders).map_err(error)?)?;
    }
    Ok(())
}

fn new_dir(parent: &Path, name: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(parent).map_err(error)?;
    let base = super::slug(name);
    for number in 1..=10000 {
        let folder = if number == 1 {
            base.clone()
        } else {
            format!("{base}-{number}")
        };
        let dir = parent.join(folder);
        match fs::create_dir(&dir) {
            Ok(()) => return dir.canonicalize().map_err(error),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(error(e)),
        }
    }
    Err(tr("Choose a different Java server name.").into())
}

pub fn create(spec: NewServer) -> Result<Entry, String> {
    if !spec.eula {
        return Err(tr("Running a server needs your agreement to the Minecraft EULA.").into());
    }
    spec.settings.check()?;
    let name = spec.name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(tr("Enter a server name up to 80 characters.").into());
    }
    if spec.software == Software::Local {
        let jar = spec
            .local_jar
            .as_deref()
            .ok_or_else(|| tr("Choose a runnable Java server JAR.").to_string())?;
        catalog::check_jar(jar)?;
    }
    let profile = catalog::resolve(name, &spec)?;
    let parent = spec
        .parent
        .unwrap_or_else(|| backend::data_dir().join("java-servers"));
    let dir = new_dir(&parent, name)?;
    let result = (|| {
        if let Some(jar) = &spec.local_jar {
            if spec.software == Software::Local {
                fs::copy(jar, dir.join(JAR)).map_err(error)?;
            }
        }
        backend::agree_eula(&dir)?;
        write_properties(&dir, &profile)?;
        save(&dir, &profile)?;
        register(&dir)
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(Entry { dir, profile })
}

fn save(dir: &Path, profile: &Profile) -> Result<(), String> {
    sources::write_file(
        &dir.join(PROFILE),
        &serde_json::to_vec_pretty(profile).map_err(error)?,
    )
}

pub fn save_settings(dir: &Path, settings: Settings) -> Result<Entry, String> {
    settings.check()?;
    let _lock = lock(dir)?;
    let mut entry = read_entry(dir.to_owned())?;
    entry.profile.settings = settings;
    save(dir, &entry.profile)?;
    Ok(entry)
}

pub fn agree_eula(dir: &Path) -> Result<(), String> {
    let _lock = lock(dir)?;
    read_entry(dir.to_owned())?;
    if dir.join("eula.txt").is_symlink() {
        return Err(tr("Choose an unlinked server EULA file.").into());
    }
    backend::agree_eula(dir)
}

fn write_properties(dir: &Path, profile: &Profile) -> Result<(), String> {
    let file = dir.join(PROPERTIES);
    let mut properties = match fs::read(&file) {
        Ok(bytes) => Properties::load_file_locating(&bytes)
            .map_err(|(e, line)| format!("{}, {} {line}: {e}", file.display(), tr("line")))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !file.is_symlink() => {
            Properties::default()
        }
        Err(e) => return Err(error(e)),
    };
    if properties.get("motd").is_none() {
        properties.put("motd", profile.name.clone());
    }
    properties.put("server-port", profile.settings.port.to_string());
    properties.put("online-mode", profile.settings.verified.to_string());
    let text = properties.store(None, &date_string(now_millis()), true);
    sources::write_file(&file, text.as_bytes())
}

fn lock(dir: &Path) -> Result<File, String> {
    let file = dir.join(LOCK);
    if file.is_symlink() {
        return Err(tr("Choose an unlinked Java server folder.").into());
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file)
        .map_err(error)?;
    file.try_lock()
        .map_err(|_| tr("Stop the Java server before making this change.").to_string())?;
    Ok(file)
}

/// Snapshots the stopped server into a private backup folder, outside its world directory.
pub fn backup(dir: &Path) -> Result<PathBuf, String> {
    backup_in(dir, &backend::data_dir().join("java-server-backups"))
}

fn backup_in(dir: &Path, root: &Path) -> Result<PathBuf, String> {
    use zip::write::SimpleFileOptions;
    let _lock = lock(dir)?;
    let entry = read_entry(dir.to_owned())?;
    fs::create_dir_all(root).map_err(error)?;
    let root = root.canonicalize().map_err(error)?;
    if root.starts_with(dir) {
        return Err(tr("Backups need a folder outside this server.").into());
    }
    let stamp = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(error)?
        .as_millis();
    let archive = root.join(format!("{}-{stamp}.zip", super::slug(&entry.profile.name)));
    let mut writer = tempfile::NamedTempFile::new_in(&root).map_err(error)?;
    let output = writer.as_file_mut();
    let mut zip = zip::ZipWriter::new(output);
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for item in fs::read_dir(folder).map_err(error)? {
            let item = item.map_err(error)?;
            let path = item.path();
            let relative = path.strip_prefix(dir).map_err(error)?;
            if matches!(
                relative.to_str(),
                Some(LOCK | LOG | "logs" | "libraries" | "cache")
            ) || item.file_name() == "session.lock"
                || (relative == Path::new(JAR) && entry.profile.software != Software::Local)
            {
                continue;
            }
            let kind = item.file_type().map_err(error)?;
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                let name = relative
                    .components()
                    .map(|p| {
                        p.as_os_str()
                            .to_str()
                            .ok_or_else(|| tr("Backup file names must be valid text.").to_string())
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .join("/");
                let mut file = File::open(&path).map_err(error)?;
                let options = SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .large_file(file.metadata().map_err(error)?.len() >= u32::MAX as u64);
                zip.start_file(name, options).map_err(error)?;
                std::io::copy(&mut file, &mut zip).map_err(error)?;
            }
        }
    }
    zip.finish().map_err(error)?;
    writer.as_file().sync_all().map_err(error)?;
    writer.persist_noclobber(&archive).map_err(error)?;
    Ok(archive)
}

/// Restores a backup to a fresh folder so the active server cannot be overwritten.
pub fn restore(archive: &Path) -> Result<Entry, String> {
    let entry = restore_in(archive, &backend::data_dir().join("java-servers"))?;
    if let Err(error) = register(&entry.dir) {
        let _ = fs::remove_dir_all(&entry.dir);
        return Err(error);
    }
    Ok(entry)
}

fn restore_in(archive: &Path, parent: &Path) -> Result<Entry, String> {
    use std::io::Read;
    let mut zip =
        horizon_port_pack::zip_intake::open(File::open(archive).map_err(error)?).map_err(error)?;
    let mut manifest = Vec::new();
    zip.by_name(PROFILE)
        .map_err(|_| tr("Choose a Horizon Java server backup.").to_string())?
        .take(64 << 10)
        .read_to_end(&mut manifest)
        .map_err(error)?;
    let profile: Profile = serde_json::from_slice(&manifest).map_err(error)?;
    profile.settings.check()?;
    let name = trf("{name} copy", &[("name", &profile.name)]);
    let dir = new_dir(parent, &name)?;
    let result = (|| {
        let mut left = crate::import::MAX_IMPORT;
        for index in 0..zip.len() {
            let mut item = zip.by_index(index).map_err(error)?;
            let name = item.name().map_err(error)?.into_owned();
            let nested = name.trim_end_matches('/');
            if nested.split('/').any(|part| {
                part.is_empty()
                    || part == "."
                    || part == ".."
                    || part.ends_with(['.', ' '])
                    || part.contains(['\\', ':'])
                    || part.chars().any(char::is_control)
            }) {
                return Err(tr("This backup contains an invalid server path.").into());
            }
            if matches!(nested, LOCK | LOG) {
                continue;
            }
            let path = dir.join(nested);
            if name.ends_with('/') {
                fs::create_dir_all(path).map_err(error)?;
            } else {
                fs::create_dir_all(path.parent().unwrap()).map_err(error)?;
                let mut file = File::create_new(path).map_err(error)?;
                let size =
                    std::io::copy(&mut (&mut item).take(left + 1), &mut file).map_err(error)?;
                left = left.checked_sub(size).ok_or_else(|| {
                    tr("This server backup exceeds the import limit.").to_string()
                })?;
            }
        }
        let mut entry = read_entry(dir.clone())?;
        entry.profile.name = name;
        // A copy can run beside its source without fighting for the same port.
        entry.profile.settings.port = super::free_port(25565, &[entry.profile.settings.port]);
        save(&dir, &entry.profile)?;
        Ok(entry)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        Profile {
            name: "House".into(),
            minecraft: "1.21.4".into(),
            software: Software::Local,
            build: String::new(),
            java_major: 21,
            java_component: "java-runtime-delta".into(),
            settings: Settings {
                port: 25612,
                memory_mib: 2048,
                verified: false,
            },
            download: catalog::Download::Local,
        }
    }

    #[test]
    fn settings_change_access_and_port_without_losing_existing_server_properties() {
        let data = tempfile::tempdir().unwrap();
        let path = data.path().join(PROPERTIES);
        fs::write(&path, "port=13\nlevel-name=worlds/survival\nwhite-list=true\nmotd=My old server\nonline-mode=true\nserver-port=25566\n").unwrap();
        write_properties(data.path(), &profile()).unwrap();
        let props = Properties::load_file(&fs::read(path).unwrap()).unwrap();
        assert_eq!(props.get("level-name"), Some("worlds/survival"));
        assert_eq!(props.get("white-list"), Some("true"));
        assert_eq!(props.get("motd"), Some("My old server"));
        assert_eq!(props.get("server-port"), Some("25612"));
        assert_eq!(props.get("online-mode"), Some("false"));
    }

    #[test]
    fn malformed_properties_are_left_in_place_and_a_live_lock_prevents_edits() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        let bytes = b"motd=bad\\uZ000\n";
        fs::write(dir.join(PROPERTIES), bytes).unwrap();
        assert!(write_properties(dir, &profile()).is_err());
        assert_eq!(fs::read(dir.join(PROPERTIES)).unwrap(), bytes);
        save(dir, &profile()).unwrap();
        let running = lock(dir).unwrap();
        assert!(save_settings(dir, Settings::default()).is_err());
        drop(running);
        assert!(save_settings(dir, Settings::default()).is_ok());
    }

    #[test]
    fn restoring_a_java_backup_creates_a_new_folder_with_the_world_and_settings() {
        let data = tempfile::tempdir().unwrap();
        let source = new_dir(data.path(), "House").unwrap();
        save(&source, &profile()).unwrap();
        fs::create_dir(source.join("world")).unwrap();
        fs::write(source.join("world/level.dat"), b"world data").unwrap();
        fs::write(source.join("world/session.lock"), b"lock").unwrap();
        let archive = backup_in(&source, &data.path().join("backups")).unwrap();
        let restored = restore_in(&archive, data.path()).unwrap();
        assert_ne!(restored.dir, source);
        assert_eq!(restored.profile.name, "House copy");
        assert_ne!(restored.profile.settings.port, profile().settings.port);
        assert_eq!(
            fs::read(restored.dir.join("world/level.dat")).unwrap(),
            b"world data"
        );
        assert!(!restored.dir.join("world/session.lock").exists());
        assert_eq!(
            fs::read(source.join("world/session.lock")).unwrap(),
            b"lock"
        );
    }
}
