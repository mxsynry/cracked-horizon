//! A device-local address book. Look codes contain only a player name and re-encoded artwork.
use crate::{
    account::{self, Accounts},
    skins,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const PREFIX: &str = "HorizonLook/1 ";
const MAX_BOOK: u64 = 8 * 1024 * 1024;
pub const ENV: &str = "HORIZON_FRIEND_LOOKS";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Friend {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Appearance>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub model: skins::Model,
    skin: Option<String>,
    cape: Option<String>,
}

impl Friend {
    pub fn face(&self) -> Option<Vec<[u8; 4]>> {
        let bytes = STANDARD.decode(self.look.as_ref()?.skin.as_ref()?).ok()?;
        crate::heads::profile_pixels(&bytes)
    }
}

pub fn file() -> PathBuf {
    crate::backend::data_dir().join("local-friends.json")
}

fn image(bytes: &[u8], cape: bool) -> Result<String, String> {
    let image = if cape {
        skins::read_cape(bytes)?
    } else {
        skins::read_skin(bytes)?
    };
    let mut out = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(STANDARD.encode(out.into_inner()))
}

pub fn share(accounts: &Accounts, name: &str) -> Result<String, String> {
    make_card(&skins::dir(), name, &accounts.look(name))
}

fn make_card(dir: &Path, name: &str, look: &skins::Look) -> Result<String, String> {
    if !account::valid_offline_name(name) || (!look.skin && !look.cape) {
        return Err("Equip a skin or cape before copying a look.".into());
    }
    let (skin, cape) = skins::files(dir, name);
    let read = |path: PathBuf, cape| image(&fs::read(path).map_err(|e| e.to_string())?, cape);
    let card = Friend {
        name: name.to_owned(),
        address: String::new(),
        look: Some(Appearance {
            model: look.model,
            skin: look.skin.then(|| read(skin, false)).transpose()?,
            cape: look.cape.then(|| read(cape, true)).transpose()?,
        }),
    };
    Ok(format!(
        "{PREFIX}{}",
        serde_json::to_string(&card).map_err(|e| e.to_string())?
    ))
}

fn valid_address(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if value.len() > 260 {
        return false;
    }
    if let Ok(socket) = value.parse::<std::net::SocketAddr>() {
        return socket.port() != 0;
    }
    let host = match value.split_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok_and(|p| p != 0) => host,
        Some(_) => return false,
        None => value,
    };
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

pub fn read(path: &Path) -> Result<Vec<Friend>, String> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BOOK + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BOOK {
        return Err("The friends list exceeds 8 MiB.".into());
    }
    let list: Vec<Friend> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if list
        .iter()
        .any(|f| !account::valid_offline_name(&f.name) || !valid_address(&f.address))
    {
        return Err("The friends list contains an invalid player or address.".into());
    }
    Ok(list)
}

pub enum Change<'a> {
    Save(&'a str, &'a str),
    Remove(&'a str),
    Paste(&'a str),
    ClearLook(&'a str),
}

pub fn change(path: &Path, change: Change<'_>) -> Result<Vec<Friend>, String> {
    let mut friends = read(path)?;
    match change {
        Change::Save(name, address) => {
            let (name, address) = (name.trim(), address.trim());
            if !account::valid_offline_name(name) {
                return Err("Use 3–16 letters, digits or underscores for a player name.".into());
            }
            if !valid_address(address) {
                return Err(
                    "Use a server address like play.example.com or 192.168.1.5:25565.".into(),
                );
            }
            if let Some(friend) = friends
                .iter_mut()
                .find(|f| f.name.eq_ignore_ascii_case(name))
            {
                friend.address = address.into();
                friend.name = name.into();
            } else {
                friends.push(Friend {
                    name: name.into(),
                    address: address.into(),
                    look: None,
                });
            }
        }
        Change::Remove(name) => friends.retain(|f| !f.name.eq_ignore_ascii_case(name)),
        Change::ClearLook(name) => {
            if let Some(f) = friends
                .iter_mut()
                .find(|f| f.name.eq_ignore_ascii_case(name))
            {
                f.look = None;
            }
        }
        Change::Paste(code) => {
            let invalid = "Copy a Horizon look code first.";
            let code = code
                .trim()
                .strip_prefix(PREFIX)
                .filter(|s| s.len() <= 96 * 1024)
                .ok_or(invalid)?;
            let mut friend: Friend = serde_json::from_str(code).map_err(|_| invalid)?;
            if !account::valid_offline_name(&friend.name) || !friend.address.is_empty() {
                return Err(invalid.into());
            }
            let look = friend.look.as_mut().ok_or(invalid)?;
            if look.skin.is_none() && look.cape.is_none() {
                return Err(invalid.into());
            }
            for (part, cape) in [(&mut look.skin, false), (&mut look.cape, true)] {
                if let Some(data) = part {
                    *data = image(&STANDARD.decode(&*data).map_err(|_| invalid)?, cape)?;
                }
            }
            if let Some(old) = friends
                .iter_mut()
                .find(|f| f.name.eq_ignore_ascii_case(&friend.name))
            {
                friend.address = old.address.clone();
                *old = friend;
            } else {
                friends.push(friend);
            }
        }
    }
    friends.sort_by_key(|f| f.name.to_ascii_lowercase());
    let bytes = serde_json::to_vec(&friends).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BOOK {
        return Err("The friends list exceeds 8 MiB.".into());
    }
    let parent = path.parent().ok_or("Missing data folder.")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(&bytes).map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(friends)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sharing_preserves_address_and_rejects_untrusted_fields() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("friends.json");
        let dir = temp.path();
        let items = skins::catalog::entries(dir);
        let look = items[0].equip(dir, "Skye", &Default::default()).unwrap();
        let look = items[3].equip(dir, "Skye", &look).unwrap();
        let code = make_card(dir, "Skye", &look).unwrap();
        assert!(!code.contains("address"));
        change(&path, Change::Save("skye", "localhost:25565")).unwrap();
        let friends = change(&path, Change::Paste(&code)).unwrap();
        assert_eq!(friends.len(), 1);
        assert!(friends[0].face().is_some());
        assert_eq!(friends[0].address, "localhost:25565");
        assert_eq!(friends[0].name, "Skye");
        assert!(change(
            &path,
            Change::Paste(&code.replace("{\"name\"", "{\"address\":\"bad\",\"name\""))
        )
        .is_err());
        assert!(change(&path, Change::Save("BAD NAME", "")).is_err());
        assert!(change(&path, Change::Save("Skye", "--bad")).is_err());
        assert!(change(&path, Change::Save("Skye", "bad:0")).is_err());
        assert!(change(&path, Change::Save("Skye", "[::1]:25565")).is_ok());
        assert!(change(&path, Change::ClearLook("SKYE")).unwrap()[0]
            .look
            .is_none());
        assert!(change(&path, Change::Remove("SKYE")).unwrap().is_empty());
        fs::write(&path, b"bad json").unwrap();
        assert!(change(&path, Change::Save("Amir", "")).is_err());
        assert_eq!(fs::read(path).unwrap(), b"bad json");
    }
}
