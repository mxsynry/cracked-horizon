//! Offline skins and capes: local PNGs or a public profile import for an offline player, kept
//! in the launcher's `skins/` folder with the model (classic arms or slim). The game gets them in
//! `HORIZON_OFFLINE_SKIN`, `HORIZON_OFFLINE_SKIN_MODEL` and `HORIZON_OFFLINE_CAPE` when that
//! name plays, and draws them on the local player (`skins::offline_skin`, `skins::offline_cape`).
//!
//! Skins are the layout every Java Edition skin uses: 64×64, or the older 64×32 (whose left arm
//! and leg are the right ones mirrored). Capes are 64×32 (or the older 22×17).
pub mod catalog;
pub mod xyrios;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SKIN_ENV: &str = "HORIZON_OFFLINE_SKIN";
pub const MODEL_ENV: &str = "HORIZON_OFFLINE_SKIN_MODEL";
pub const CAPE_ENV: &str = "HORIZON_OFFLINE_CAPE";
const MAX_TEXTURES: u64 = 32 * 1024;
const MAX_PNG: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Provider {
    #[default]
    Ely,
    Minecraft,
    Laby,
    TLauncher,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ely => "Ely.by",
            Self::Minecraft => "Minecraft",
            Self::Laby => horizon_addresses::LABY_NAME,
            Self::TLauncher => "TLauncher",
        }
    }
}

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

pub(crate) fn copy_look(dir: &Path, from: &str, to: &str, look: &Look) -> Result<Look, String> {
    if !safe_local_name(from) || !safe_local_name(to) {
        return Err("Choose a valid profile before saving a look.".into());
    }
    let (skin, cape) = files(dir, from);
    let mut saved = look.clone();
    for (path, kept, is_cape) in [
        (skin, &mut saved.skin, false),
        (cape, &mut saved.cape, true),
    ] {
        if *kept && path.is_file() {
            keep(dir, to, &path, is_cape)?;
        } else {
            *kept = false;
        }
    }
    Ok(saved)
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
    if !safe_local_name(name) {
        return Err("Choose a valid player name before saving a skin.".into());
    }
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    match cape {
        false => read_skin(&bytes).map(|_| ())?,
        true => read_cape(&bytes).map(|_| ())?,
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (skin, cape_file) = files(dir, name);
    let to = if cape { cape_file } else { skin };
    keep_bytes(&to, &bytes)
}

/// A skin and cape fetched from a public profile, held until the player asks to keep
/// them. The launcher never gives a remote URL to the game: it validates and keeps local PNGs.
pub struct RemoteLook {
    pub(crate) skin: Option<(Vec<u8>, Model)>,
    pub(crate) cape: Option<Vec<u8>>,
}

impl RemoteLook {
    pub fn has_skin(&self) -> bool {
        self.skin.is_some()
    }
    pub fn has_cape(&self) -> bool {
        self.cape.is_some()
    }
    pub fn skin_png(&self) -> Option<(&[u8], Model)> {
        self.skin
            .as_ref()
            .map(|(bytes, model)| (bytes.as_slice(), *model))
    }
    pub fn cape_png(&self) -> Option<&[u8]> {
        self.cape.as_deref()
    }
}

/// A public skin lookup, with no login credentials and a fixed list of texture hosts.
pub fn fetch(provider: Provider, name: &str) -> Result<RemoteLook, String> {
    use horizon_addresses::{ELY_TEXTURES, LABY_USERS, MOJANG_PROFILES, TLAUNCHER_TEXTURES};
    let name = name.trim();
    if !crate::account::valid_offline_name(name) {
        return Err("Choose a valid player name before looking up a skin.".into());
    }
    let missing = || format!("{} has no public skin or cape for {name}.", provider.name());
    let value = match provider {
        Provider::Ely => {
            let first = json_from(&format!("{ELY_TEXTURES}{name}"));
            let lower = name.to_ascii_lowercase();
            let result = match first {
                Ok(Some(profile)) => Ok(Some(profile)),
                _ if lower != name => json_from(&format!("{ELY_TEXTURES}{lower}")),
                other => other,
            };
            let primary = result
                .and_then(|v| v.ok_or_else(missing))
                .and_then(|profile| download_look(&profile, provider));
            return match primary {
                Ok(look) if look.skin.is_some() => Ok(look),
                other => match ely_png(&lower) {
                    Ok(bytes) => Ok(RemoteLook {
                        skin: Some((bytes, Model::Classic)),
                        cape: other.ok().and_then(|look| look.cape),
                    }),
                    Err(_) => other,
                },
            };
        }
        Provider::TLauncher => json_from(&format!("{TLAUNCHER_TEXTURES}{name}"))?,
        Provider::Minecraft | Provider::Laby => {
            // Laby keeps historical looks too. Resolve the current profile by its stable UUID,
            // so a recycled name or an inactive cape never selects an old texture.
            let (url, field) = if provider == Provider::Laby {
                (format!("{LABY_USERS}{name}/get-profile"), "uuid")
            } else {
                (format!("{MOJANG_PROFILES}{name}"), "id")
            };
            let profile = json_from(&url)?.ok_or_else(missing)?;
            let uuid = profile[field]
                .as_str()
                .and_then(crate::heads::parse_uuid)
                .ok_or("The skin service returned an invalid profile ID.")?;
            let profile = json_from(&format!(
                "https://sessionserver.mojang.com/session/minecraft/profile/{uuid:032x}"
            ))?
            .ok_or_else(missing)?;
            minecraft_textures(&profile)?
        }
    }
    .ok_or_else(missing)?;
    download_look(&value, provider)
}

fn download_look(value: &Value, provider: Provider) -> Result<RemoteLook, String> {
    let (skin, cape) = textures(value, provider)?;
    if skin.is_none() && cape.is_none() {
        return Err(format!(
            "{} has no public skin or cape for this player.",
            provider.name()
        ));
    }
    let skin = skin
        .map(|(url, model)| {
            normalise_png(fetch_png(&url, provider, false)?, false).map(|bytes| (bytes, model))
        })
        .transpose()?;
    let cape = cape
        .map(|url| normalise_png(fetch_png(&url, provider, true)?, true))
        .transpose();
    // An optional cape being unavailable must never discard a working skin.
    let cape = if skin.is_some() {
        cape.unwrap_or_default()
    } else {
        cape?
    };
    Ok(RemoteLook { skin, cape })
}

fn ely_png(name: &str) -> Result<Vec<u8>, String> {
    let url = format!("{}{name}.png", horizon_addresses::ELY_SKINS);
    normalise_png(fetch_png(&url, Provider::Ely, false)?, false)
}

fn normalise_png(bytes: Vec<u8>, cape: bool) -> Result<Vec<u8>, String> {
    if let Some((w, h)) = png_dimensions(&bytes) {
        if (128..=1024).contains(&w) && w % 64 == 0 && (h == w / 2 || (!cape && h == w)) {
            let image = image::imageops::resize(
                &decode(&bytes)?,
                64,
                h * 64 / w,
                image::imageops::FilterType::Nearest,
            );
            return encode(&image);
        }
    }
    if cape {
        read_cape(&bytes)?;
    } else {
        read_skin(&bytes)?;
    }
    Ok(bytes)
}

fn encode(image: &image::RgbaImage) -> Result<Vec<u8>, String> {
    let mut output = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut output, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

fn json_from(url: &str) -> Result<Option<Value>, String> {
    match agent(url).get(url).call() {
        Ok(response) if response.status() == 204 => Ok(None),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Ok(response) if response.status() == 200 => {
            let limit = if url.starts_with(horizon_addresses::LABY_USERS) {
                1024 * 1024
            } else {
                MAX_TEXTURES
            };
            let bytes = read_limited(response, limit)?;
            serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| "The service returned an unreadable skin profile.".into())
        }
        Ok(response) => Err(format!(
            "The skin service returned HTTP {}.",
            response.status()
        )),
        Err(error) => Err(format!("The skin service could not be reached: {error}")),
    }
}

pub(crate) fn minecraft_textures(profile: &Value) -> Result<Option<Value>, String> {
    use base64::Engine;
    let Some(property) = profile["properties"]
        .as_array()
        .and_then(|properties| properties.iter().find(|entry| entry["name"] == "textures"))
    else {
        return Ok(None);
    };
    let data = property["value"]
        .as_str()
        .and_then(|value| base64::engine::general_purpose::STANDARD.decode(value).ok())
        .ok_or("Minecraft returned an invalid texture property.")?;
    let mut value: Value = serde_json::from_slice(&data)
        .map_err(|_| "Minecraft returned an unreadable skin profile.")?;
    Ok(value
        .as_object_mut()
        .and_then(|value| value.remove("textures")))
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

fn fetch_png(url: &str, provider: Provider, cape: bool) -> Result<Vec<u8>, String> {
    let mut target = url.to_owned();
    for _ in 0..3 {
        let url = target.as_str();
        let response = agent(url).get(url).call().map_err(|error| {
            format!("Could not download a {} texture: {error}", provider.name())
        })?;
        if matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
            let location = response
                .header("Location")
                .ok_or("Missing skin redirect target.")?;
            target = texture_url(location, provider, cape)?;
            continue;
        }
        if response.status() != 200 {
            return Err(format!(
                "{} returned HTTP {} for a texture.",
                provider.name(),
                response.status()
            ));
        }
        return read_limited(response, MAX_PNG);
    }
    Err("Too many redirects while fetching the texture.".into())
}

type TextureUrls = (Option<(String, Model)>, Option<String>);

fn textures(value: &Value, provider: Provider) -> Result<TextureUrls, String> {
    let skin = value
        .get("SKIN")
        .map(|part| {
            let url = part
                .get("url")
                .and_then(Value::as_str)
                .ok_or("The profile did not name a skin texture.")?;
            let model = match part.pointer("/metadata/model").and_then(Value::as_str) {
                Some("slim") => Model::Slim,
                _ => Model::Classic,
            };
            Ok::<_, String>((texture_url(url, provider, false)?, model))
        })
        .transpose()?;
    let cape = value
        .get("CAPE")
        .or_else(|| value.get("CLOAK"))
        .map(|part| {
            let url = part
                .get("url")
                .and_then(Value::as_str)
                .ok_or("The profile did not name a cape texture.")?;
            texture_url(url, provider, true)
        })
        .transpose();
    let cape = if skin.is_some() {
        cape.unwrap_or_default()
    } else {
        cape?
    };
    Ok((skin, cape))
}

fn texture_url(raw: &str, provider: Provider, cape: bool) -> Result<String, String> {
    let unsupported = || format!("{} named an unsupported texture URL.", provider.name());
    let mut url = reqwest::Url::parse(raw).map_err(|_| unsupported())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(unsupported());
    }
    let path = url.path();
    let allowed = match (provider, url.host_str()) {
        (Provider::Ely, Some("ely.by")) => {
            let prefix = if cape {
                "/storage/cloaks/"
            } else {
                "/storage/skins/"
            };
            path.strip_prefix(prefix)
                .and_then(|name| name.strip_suffix(".png"))
                .is_some_and(|name| !name.is_empty() && name.bytes().all(|c| c.is_ascii_hexdigit()))
        }
        (Provider::Ely | Provider::Minecraft | Provider::Laby, Some("textures.minecraft.net")) => {
            path.strip_prefix("/texture/")
                .is_some_and(|hash| !hash.is_empty() && hash.bytes().all(|c| c.is_ascii_hexdigit()))
        }
        (Provider::TLauncher, Some(horizon_addresses::TLAUNCHER_HOST)) => path
            .strip_prefix(if cape {
                "/skin/fileservice/capes/"
            } else {
                "/skin/fileservice/skins/"
            })
            .and_then(|file| file.strip_suffix(".png"))
            .is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            }),
        _ => false,
    };
    if !allowed {
        return Err(unsupported());
    }
    url.set_scheme("https").map_err(|_| unsupported())?;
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
    if !safe_local_name(name) {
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

// The generated name file can be edited by hand. Only use a name that can be a single filename
// component on every launcher platform.
fn safe_local_name(name: &str) -> bool {
    let player = !name.is_empty()
        && name.len() <= 16
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    let id = name.strip_prefix("msa-offline-").unwrap_or(name);
    player || (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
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
