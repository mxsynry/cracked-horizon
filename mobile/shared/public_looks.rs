//! Public texture lookup. The response can only name textures on the chosen provider's public hosts.
use base64::Engine as _;
use serde_json::Value;
use std::{io::Read, time::Duration};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Minecraft,
    Ely,
    Laby,
    TLauncher,
}

impl Provider {
    pub const ALL: [Self; 4] = [Self::Minecraft, Self::Ely, Self::Laby, Self::TLauncher];

    pub fn name(self) -> &'static str {
        match self {
            Self::Minecraft => "Minecraft",
            Self::Ely => "Ely.by",
            Self::Laby => "Laby.net",
            Self::TLauncher => "TLauncher",
        }
    }
}

fn download(url: &str, maximum: u64) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        .https_only(true)
        .build();
    let response = agent
        .get(url)
        .set("User-Agent", "Horizon Offline")
        .call()
        .map_err(|_| "The public skin service did not respond.")?;
    if response.status() != 200 {
        return Err("The public skin service returned no texture.".into());
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > maximum {
        return Err("The public texture was too large.".into());
    }
    Ok(bytes)
}

fn get(url: &str) -> Result<Value, String> {
    serde_json::from_slice(&download(url, 256 << 10)?).map_err(|e| e.to_string())
}

fn mojang(profile: &Value, field: &str) -> Result<Value, String> {
    let id = profile[field].as_str().unwrap_or_default().replace('-', "");
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("This player has no valid Minecraft profile.".into());
    }
    let record = get(&format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{id}"
    ))?;
    let property = record["properties"]
        .as_array()
        .and_then(|p| p.iter().find(|p| p["name"] == "textures"))
        .and_then(|value| value["value"].as_str())
        .ok_or("This player has no public textures.")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(property)
        .map_err(|e| e.to_string())?;
    let doc: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(doc["textures"].clone())
}

fn texture(raw: &str, provider: Provider, cape: bool) -> Option<Url> {
    let mut url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let id = match (provider, url.host_str()) {
        (Provider::Minecraft | Provider::Ely | Provider::Laby, Some("textures.minecraft.net")) => {
            url.path()
                .strip_prefix("/texture/")
                .filter(|id| id.bytes().all(|b| b.is_ascii_hexdigit()))
        }
        (Provider::Ely, Some("ely.by")) => url
            .path()
            .strip_prefix(if cape {
                "/storage/cloaks/"
            } else {
                "/storage/skins/"
            })
            .and_then(|id| id.strip_suffix(".png"))
            .filter(|id| id.bytes().all(|b| b.is_ascii_hexdigit())),
        (Provider::TLauncher, Some("auth.tlauncher.org")) => url
            .path()
            .strip_prefix(if cape {
                "/skin/fileservice/capes/"
            } else {
                "/skin/fileservice/skins/"
            })
            .and_then(|id| id.strip_suffix(".png"))
            .filter(|id| {
                id.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            }),
        _ => None,
    }?;
    if id.is_empty() {
        return None;
    }
    url.set_scheme("https").ok()?;
    Some(url)
}

pub fn fetch(provider: Provider, name: &str, cape: bool) -> Result<(Vec<u8>, bool), String> {
    if !(1..=16).contains(&name.len())
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("Use a player name with letters, numbers or underscores.".into());
    }
    let profile = match provider {
        Provider::Minecraft => mojang(
            &get(&format!(
                "https://api.mojang.com/users/profiles/minecraft/{name}"
            ))?,
            "id",
        )?,
        Provider::Laby => mojang(
            &get(&format!("https://laby.net/api/v2/user/{name}/get-profile"))?,
            "uuid",
        )?,
        Provider::TLauncher => get(&format!(
            "https://auth.tlauncher.org/skin/profile/texture/login/{name}"
        ))?,
        Provider::Ely => {
            let lower = name.to_ascii_lowercase();
            match get(&format!("https://skinsystem.ely.by/textures/{name}"))
                .or_else(|_| get(&format!("https://skinsystem.ely.by/textures/{lower}")))
            {
                Ok(record) if cape || record["SKIN"].is_object() => record,
                _ if !cape => {
                    let bytes = download(
                        &format!("https://skinsystem.ely.by/skins/{lower}.png"),
                        512 << 10,
                    )?;
                    return Ok((bytes, false));
                }
                _ => return Err("Ely.by does not have a public cape for this player.".into()),
            }
        }
    };
    let part = if cape {
        profile.get("CAPE").or_else(|| profile.get("CLOAK"))
    } else {
        profile.get("SKIN")
    };
    let part =
        part.ok_or_else(|| format!("{} has no public texture for {name}.", provider.name()))?;
    let url = part["url"]
        .as_str()
        .and_then(|raw| texture(raw, provider, cape))
        .ok_or("Unsupported texture address.")?;
    Ok((
        download(url.as_str(), 512 << 10)?,
        part["metadata"]["model"] == "slim",
    ))
}
