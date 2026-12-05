//! Offline skins and capes: local PNGs or an optional Ely.by import for an offline player, kept
//! in the launcher's `skins/` folder with the model (classic arms or slim). The game gets them in
//! `HORIZON_OFFLINE_SKIN`, `HORIZON_OFFLINE_SKIN_MODEL` and `HORIZON_OFFLINE_CAPE` when that
//! name plays, and draws them on the local player (`skins::offline_skin`, `skins::offline_cape`).
//!
//! Skins are the layout every Java Edition skin uses: 64×64, or the older 64×32 (whose left arm
//! and leg are the right ones mirrored). Capes are 64×32 (or the older 22×17).
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SKIN_ENV: &str = "HORIZON_OFFLINE_SKIN";
pub const MODEL_ENV: &str = "HORIZON_OFFLINE_SKIN_MODEL";
pub const CAPE_ENV: &str = "HORIZON_OFFLINE_CAPE";
const ELY_TEXTURES: &str = "https://skinsystem.ely.by/textures/";
const MAX_TEXTURES: u64 = 32 * 1024;
const MAX_PNG: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    /// Four-pixel arms ("Steve").
    #[default]
    Classic,
    /// Three-pixel arms ("Alex").
    Slim,
}

impl Model {
    pub fn name(self) -> &'static str {
        match self {
            Model::Classic => "classic",
            Model::Slim => "slim",
        }
    }
}

/// What an offline name wears.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    #[serde(default)]
    pub model: Model,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skin: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cape: bool,
}

/// Where an offline name's files are: `skins/<name>.png` and `skins/<name>.cape.png`, the name
/// in lowercase (offline names are kept once in any case).
pub fn files(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let key = name.to_ascii_lowercase();
    (
        dir.join(format!("{key}.png")),
        dir.join(format!("{key}.cape.png")),
    )
}

pub fn dir() -> PathBuf {
    crate::backend::data_dir().join("skins")
}

fn decode(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map(|i| i.to_rgba8())
        .map_err(|_| "That isn't a PNG picture.".to_string())
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    (bytes.len() >= 24 && &bytes[..8] == PNG && &bytes[12..16] == b"IHDR").then(|| {
        (
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
        )
    })
}

/// A skin's picture, if it is one: 64×64 or 64×32.
pub fn read_skin(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    if let Some((w, h)) = png_dimensions(bytes) {
        if !matches!((w, h), (64, 64) | (64, 32)) {
            return Err(format!(
                "A skin is 64×64 (or the older 64×32) pixels; this one is {w}×{h}."
            ));
        }
    }
    let png = decode(bytes)?;
    match png.dimensions() {
        (64, 64) | (64, 32) => Ok(png),
        (w, h) => Err(format!(
            "A skin is 64×64 (or the older 64×32) pixels; this one is {w}×{h}."
        )),
    }
}

/// A cape's picture, if it is one: 64×32 or 22×17.
pub fn read_cape(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    if let Some((w, h)) = png_dimensions(bytes) {
        if !matches!((w, h), (64, 32) | (22, 17)) {
            return Err(format!(
                "A cape is 64×32 (or the older 22×17) pixels; this one is {w}×{h}."
            ));
        }
    }
    let png = decode(bytes)?;
    match png.dimensions() {
        (64, 32) | (22, 17) => Ok(png),
        (w, h) => Err(format!(
            "A cape is 64×32 (or the older 22×17) pixels; this one is {w}×{h}."
        )),
    }
}

/// A part of the skin copied to the front view: from (x, y), its size, to (x, y), mirrored.
type Part = (u32, u32, u32, u32, u32, u32, bool);

/// The front of the player, 16×32 texels: head, body, arms and legs, each with its outer layer
/// over it (64×64 skins have one for every part; 64×32 only for the head).
pub fn front(skin: &image::RgbaImage, model: Model) -> Vec<[u8; 4]> {
    let w = 16usize;
    let mut out = vec![[0u8; 4]; w * 32];
    let modern = skin.height() == 64;
    let arm = if model == Model::Slim { 3 } else { 4 };
    let mut base: Vec<Part> = vec![
        (8, 8, 8, 8, 4, 0, false),            // head
        (20, 20, 8, 12, 4, 8, false),         // body
        (44, 20, arm, 12, 4 - arm, 8, false), // right arm, on the viewer's left
        (4, 20, 4, 12, 4, 20, false),         // right leg
    ];
    let mut outer: Vec<Part> = vec![(40, 8, 8, 8, 4, 0, false)];
    if modern {
        base.extend([
            (36, 52, arm, 12, 12, 8, false),
            (20, 52, 4, 12, 8, 20, false),
        ]);
        outer.extend([
            (20, 36, 8, 12, 4, 8, false),
            (44, 36, arm, 12, 4 - arm, 8, false),
            (52, 52, arm, 12, 12, 8, false),
            (4, 36, 4, 12, 4, 20, false),
            (4, 52, 4, 12, 8, 20, false),
        ]);
    } else {
        base.extend([(44, 20, arm, 12, 12, 8, true), (4, 20, 4, 12, 8, 20, true)]);
    }
    for (layer, parts) in [base, outer].into_iter().enumerate() {
        for (fx, fy, pw, ph, tx, ty, mirrored) in parts {
            for dy in 0..ph {
                for dx in 0..pw {
                    let sx = if mirrored { fx + pw - 1 - dx } else { fx + dx };
                    let c = skin.get_pixel(sx, fy + dy).0;
                    // The base layer is opaque in game; the outer one shows where it is drawn.
                    if layer == 0 || c[3] > 0 {
                        out[(ty + dy) as usize * w + (tx + dx) as usize] = [c[0], c[1], c[2], 255];
                    }
                }
            }
        }
    }
    out
}

/// The cape's outside, 10×16 texels.
pub fn cape_front(cape: &image::RgbaImage) -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity(160);
    for y in 1..17 {
        for x in 1..11 {
            out.push(cape.get_pixel(x, y).0);
        }
    }
    out
}

/// Keeps `file` as `name`'s skin (or cape), checked first.
pub fn keep(dir: &Path, name: &str, file: &Path, cape: bool) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    match cape {
        false => read_skin(&bytes).map(|_| ())?,
        true => read_cape(&bytes).map(|_| ())?,
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (skin, cape_file) = files(dir, name);
    let to = if cape { cape_file } else { skin };
    std::fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))
}

/// A skin and cape fetched from Ely.by, held until the player is still present and asks to keep
/// them. The launcher never gives a remote URL to the game: it validates and keeps local PNGs.
pub struct RemoteLook {
    skin: Option<(Vec<u8>, Model)>,
    cape: Option<Vec<u8>>,
}

/// Ely.by documents this public endpoint for both its own and proxied Minecraft textures.
/// Only the provider's storage and Mojang's texture host may supply the PNGs it names.
pub fn fetch_ely(name: &str) -> Result<RemoteLook, String> {
    if !crate::account::valid_offline_name(name) {
        return Err("Choose a valid player name before looking up a skin.".into());
    }
    let url = format!("{ELY_TEXTURES}{name}");
    let response = match agent(&url).get(&url).call() {
        Ok(response) => response,
        Err(ureq::Error::Status(404, _)) => {
            return Err("Ely.by has no skin or cape for this name.".into());
        }
        Err(error) => return Err(format!("Ely.by could not be reached: {error}")),
    };
    if response.status() == 204 {
        return Err("Ely.by has no skin or cape for this name.".into());
    }
    let json = read_limited(response, MAX_TEXTURES)?;
    let value: Value = serde_json::from_slice(&json)
        .map_err(|_| "Ely.by returned an unreadable texture description.")?;
    let (skin, cape) = ely_textures(&value)?;
    let skin = skin
        .map(|(url, model)| {
            let bytes = fetch_png(&url)?;
            read_skin(&bytes)?;
            Ok::<_, String>((bytes, model))
        })
        .transpose()?;
    let cape = cape
        .map(|url| {
            let bytes = fetch_png(&url)?;
            read_cape(&bytes)?;
            Ok::<_, String>(bytes)
        })
        .transpose()?;
    Ok(RemoteLook { skin, cape })
}

fn agent(url: &str) -> ureq::Agent {
    crate::proxy::agent(
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .redirects(0)
            .user_agent(&format!("horizon-launcher/{}", crate::backend::VERSION)),
        url,
    )
    .build()
}

fn read_limited(response: ureq::Response, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read the skin download: {e}"))?;
    if bytes.len() as u64 > limit {
        return Err("The skin download is too large.".into());
    }
    Ok(bytes)
}

fn fetch_png(url: &str) -> Result<Vec<u8>, String> {
    let response = agent(url)
        .get(url)
        .call()
        .map_err(|error| format!("Could not download an Ely.by texture: {error}"))?;
    read_limited(response, MAX_PNG)
}

fn ely_textures(value: &Value) -> Result<(Option<(String, Model)>, Option<String>), String> {
    let skin = value
        .get("SKIN")
        .map(|part| {
            let url = part
                .get("url")
                .and_then(Value::as_str)
                .ok_or("Ely.by did not name a skin texture.")?;
            let model = match part.pointer("/metadata/model").and_then(Value::as_str) {
                Some("slim") => Model::Slim,
                _ => Model::Classic,
            };
            Ok::<_, String>((texture_url(url, false)?, model))
        })
        .transpose()?;
    let cape = value
        .get("CAPE")
        .map(|part| {
            let url = part
                .get("url")
                .and_then(Value::as_str)
                .ok_or("Ely.by did not name a cape texture.")?;
            texture_url(url, true)
        })
        .transpose()?;
    if skin.is_none() && cape.is_none() {
        return Err("Ely.by has no skin or cape for this name.".into());
    }
    Ok((skin, cape))
}

fn texture_url(raw: &str, cape: bool) -> Result<String, String> {
    let mut url = reqwest::Url::parse(raw).map_err(|_| "Ely.by named an invalid texture URL.")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Ely.by named an unsupported texture URL.".into());
    }
    let path = url.path();
    let allowed = match url.host_str() {
        Some("ely.by") => {
            let prefix = if cape {
                "/storage/cloaks/"
            } else {
                "/storage/skins/"
            };
            path.strip_prefix(prefix)
                .and_then(|name| name.strip_suffix(".png"))
                .is_some_and(|name| !name.is_empty() && name.bytes().all(|c| c.is_ascii_hexdigit()))
        }
        Some("textures.minecraft.net") => path
            .strip_prefix("/texture/")
            .is_some_and(|hash| !hash.is_empty() && hash.bytes().all(|c| c.is_ascii_hexdigit())),
        _ => false,
    };
    if !allowed {
        return Err("Ely.by named an unsupported texture URL.".into());
    }
    url.set_scheme("https")
        .map_err(|_| "Ely.by named an unsupported texture URL.")?;
    Ok(url.to_string())
}

/// Keep a validated remote look for a still-present offline player. A missing remote cape leaves
/// an existing local cape alone; the same applies to a missing skin.
pub fn keep_remote(
    dir: &Path,
    name: &str,
    remote: &RemoteLook,
    current: &Look,
) -> Result<Look, String> {
    if !crate::account::valid_offline_name(name) {
        return Err("The offline player name is no longer valid.".into());
    }
    if let Some((bytes, _)) = &remote.skin {
        read_skin(bytes)?;
    }
    if let Some(bytes) = &remote.cape {
        read_cape(bytes)?;
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (skin_file, cape_file) = files(dir, name);
    let mut look = current.clone();
    if let Some((bytes, model)) = &remote.skin {
        keep_bytes(&skin_file, bytes)?;
        look.skin = true;
        look.model = *model;
    }
    if let Some(bytes) = &remote.cape {
        keep_bytes(&cape_file, bytes)?;
        look.cape = true;
    }
    Ok(look)
}

fn keep_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("Could not find the skins folder.")?;
    let mut tmp =
        tempfile::NamedTempFile::new_in(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.persist(path)
        .map_err(|e| format!("{}: {}", path.display(), e.error))?;
    Ok(())
}

/// Drops a forgotten name's files (`Accounts::remove_offline`); missing files are fine.
pub fn forget(dir: &Path, name: &str) {
    let (skin, cape) = files(dir, name);
    let _ = std::fs::remove_file(skin);
    let _ = std::fs::remove_file(cape);
}

/// The variables the game gets for `name`'s look.
pub fn env(dir: &Path, name: &str, look: &Look) -> Vec<(&'static str, String)> {
    let (skin, cape) = files(dir, name);
    let mut out = Vec::new();
    if look.skin && skin.is_file() {
        out.push((SKIN_ENV, skin.to_string_lossy().into_owned()));
        out.push((MODEL_ENV, look.model.name().to_string()));
    }
    if look.cape && cape.is_file() {
        out.push((CAPE_ENV, cape.to_string_lossy().into_owned()));
    }
    out
}

#[cfg(test)]
#[path = "skins/tests.rs"]
mod tests;
