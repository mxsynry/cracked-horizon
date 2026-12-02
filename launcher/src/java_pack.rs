//! Install a Modrinth Java modpack as a Java instance. Its remote files are checked against the
//! pack's SHA-1 values; client overrides stay inside the new game folder.

use crate::{backend, instances, loaders, mojang};
use horizon_port_pack::import::Pack;
use sha1::Sha1;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_OVERRIDE: u64 = 512 << 20;
const MAX_OVERRIDES: u64 = 1 << 30;

fn safe_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains(['\\', ':', '\0']) {
        return Err(format!("Unsafe modpack path: {name:?}"));
    }
    let path = Path::new(name);
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("Unsafe modpack path: {name:?}"));
    }
    Ok(path.to_path_buf())
}

fn allowed(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some("cdn.modrinth.com" | "github.com" | "raw.githubusercontent.com" | "gitlab.com")
        )
}

fn download(file: &horizon_port_pack::import::PackFile, stage: &Path) -> Result<(), String> {
    let target = safe_path(&file.path)?;
    let sha1 = file
        .sha1
        .as_deref()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("{} has no valid SHA-1 in the modpack.", file.path))?;
    let url = file
        .downloads
        .iter()
        .find(|url| allowed(url))
        .ok_or_else(|| format!("{} has no allowed HTTPS download.", file.path))?;
    let path = stage.join(target);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let response = backend::get(url)?;
    let mut output = File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hash = horizon_port_pack::fetch::hash_reader::<Sha1>(response.into_reader(), &mut output)
        .map_err(|e| format!("{}: {e}", file.path))?;
    if !format!("{hash:x}").eq_ignore_ascii_case(sha1) {
        return Err(format!("{} did not match the modpack SHA-1.", file.path));
    }
    output
        .sync_all()
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn overrides(archive: &Path, stage: &Path) -> Result<usize, String> {
    let file = File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    let mut copied = 0;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        let Some(relative) = name
            .strip_prefix("client-overrides/")
            .or_else(|| name.strip_prefix("overrides/"))
        else {
            continue;
        };
        let relative = safe_path(relative)?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(format!("The modpack contains a symbolic link: {name}"));
        }
        total = total.saturating_add(entry.size());
        if entry.size() > MAX_OVERRIDE || total > MAX_OVERRIDES {
            return Err("The modpack overrides are too large.".into());
        }
        let target = stage.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut output = File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        let size = std::io::copy(&mut entry.by_ref().take(MAX_OVERRIDE + 1), &mut output)
            .map_err(|e| format!("{name}: {e}"))?;
        if size != entry.size() || size > MAX_OVERRIDE {
            return Err(format!("{name}: wrong or excessive size"));
        }
        copied += 1;
    }
    Ok(copied)
}

fn name_for(pack: &Pack, file: &Path, requested: Option<&str>) -> String {
    let base = requested
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .or_else(|| (!pack.name.trim().is_empty()).then_some(pack.name.trim()))
        .or_else(|| file.file_stem().and_then(|s| s.to_str()))
        .unwrap_or("Modpack");
    let names: Vec<String> = instances::list()
        .into_iter()
        .map(|i| i.name.to_ascii_lowercase())
        .collect();
    (1..)
        .map(|n| {
            if n == 1 {
                base.to_owned()
            } else {
                format!("{base} ({n})")
            }
        })
        .find(|name| !names.contains(&name.to_ascii_lowercase()))
        .unwrap()
}

/// Import a `.mrpack` into a new Java instance, with its Minecraft and loader versions.
pub fn install_mrpack(
    file: &Path,
    name: Option<&str>,
    progress: &dyn Fn(String, f32),
) -> Result<instances::Instance, String> {
    let pack = horizon_port_pack::import::import(file)?;
    if pack.format != "mrpack" {
        return Err("Java modpack install accepts a Modrinth .mrpack file.".into());
    }
    mojang::relative(&pack.minecraft)?;
    let minecraft = pack.minecraft.as_str();
    let versions = crate::minecraft_versions::load()?;
    versions.find(minecraft)?;
    let loader = if pack.loader.is_empty() {
        if pack.files.iter().any(|file| file.path.starts_with("mods/")) {
            return Err("The modpack lists Java mods but no mod loader.".into());
        }
        None
    } else {
        if pack.loader_version.is_empty() {
            return Err("The modpack has no loader version.".into());
        }
        Some(loaders::Loader {
            kind: loaders::Kind::parse(&pack.loader)?,
            version: pack.loader_version.clone(),
        })
    };
    let game_home = backend::game_home();
    fs::create_dir_all(&game_home).map_err(|e| format!("{}: {e}", game_home.display()))?;
    let stage = tempfile::Builder::new()
        .prefix(".java-pack-")
        .tempdir_in(&game_home)
        .map_err(|e| e.to_string())?;
    let files: Vec<_> = pack
        .files
        .iter()
        .filter(|f| f.client != "unsupported")
        .collect();
    for (index, entry) in files.iter().enumerate() {
        progress(
            crate::i18n::trf(
                "Downloading {file} ({done}/{total})",
                &[
                    ("file", &entry.path),
                    ("done", &(index + 1).to_string()),
                    ("total", &files.len().to_string()),
                ],
            ),
            (index as f32 / files.len() as f32) * 0.9,
        );
        download(entry, stage.path())?;
    }
    let copied = overrides(file, stage.path())?;
    progress(
        crate::i18n::trf(
            "Added {count} modpack overrides",
            &[("count", &copied.to_string())],
        ),
        0.95,
    );
    let chosen = name_for(&pack, file, name);
    let instance = instances::create_java(&chosen, minecraft)?;
    let placed = (|| -> Result<instances::Instance, String> {
        for entry in fs::read_dir(stage.path()).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            fs::rename(entry.path(), instance.home.join(entry.file_name()))
                .map_err(|e| format!("{}: {e}", entry.path().display()))?;
        }
        instances::edit(&instance.id, |meta| {
            if let Some(java) = meta.java.as_mut() {
                java.loader = loader;
            }
        })
    })();
    if placed.is_err() {
        let _ = instances::delete(&instance.id);
    }
    if placed.is_ok() {
        progress(crate::i18n::tr("Modpack installed").into(), 1.);
    }
    placed
}

#[cfg(test)]
#[path = "java_pack/tests.rs"]
mod tests;
