//! Appearance and name changes for the signed-in player's Minecraft profile.
use super::*;
use crate::skins;
use std::io::Read as _;

#[derive(Clone, Debug)]
pub enum Edit {
    Read,
    Skin(PathBuf, skins::Model),
    ResetSkin,
    Cape(Option<String>),
    Name(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cape {
    pub id: String,
    pub title: String,
    pub active: bool,
}

fn capes(profile: &Value) -> Vec<Cape> {
    profile["capes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|cape| {
            let id = str_field(cape, "id").filter(|id| !id.is_empty())?;
            Some(Cape {
                title: str_field(cape, "alias")
                    .filter(|alias| !alias.is_empty())
                    .unwrap_or_else(|| "Cape".into()),
                active: cape["state"] == "ACTIVE",
                id,
            })
        })
        .collect()
}

pub fn apply(uuid: &str, edit: Edit) -> Result<Vec<Cape>, String> {
    apply_at(
        &Endpoints::live(),
        client_id().as_deref(),
        store(),
        &Accounts::path(),
        uuid,
        edit,
    )
}

pub fn local_name(uuid: &str, name: &str) -> Result<(), String> {
    let _operation = session::lock(store())?;
    let mut accounts = Accounts::load();
    accounts.set_local_microsoft_name(&skins::dir(), uuid, name)?;
    accounts.save()
}

pub fn host_nickname(uuid: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if !name.is_empty() && !valid_offline_name(name) {
        return Err("Use 3–16 letters, digits or underscores for the nickname.".into());
    }
    let _operation = session::lock(store())?;
    let mut accounts = Accounts::load();
    if !accounts
        .accounts
        .iter()
        .any(|account| account.uuid == uuid && !account.is_local_microsoft())
    {
        return Err("Choose a signed-in Minecraft: Java Edition profile.".into());
    }
    if name.is_empty() {
        accounts.host_nicknames.remove(uuid);
    } else {
        accounts
            .host_nicknames
            .insert(uuid.to_owned(), name.to_owned());
    }
    accounts.save()
}

pub(super) fn apply_at(
    ep: &Endpoints,
    client: Option<&str>,
    store: &dyn SecretStore,
    path: &Path,
    uuid: &str,
    edit: Edit,
) -> Result<Vec<Cape>, String> {
    let _operation = session::lock(store)?;
    let accounts = Accounts::load_from(path);
    let account = accounts
        .accounts
        .iter()
        .find(|account| account.uuid == uuid)
        .ok_or("That account is no longer signed in.")?;
    if account.is_local_microsoft() {
        return Err("Minecraft.net changes require a Minecraft: Java Edition profile.".into());
    }
    let mut secrets = session::read(store, uuid)?.ok_or(SIGN_IN_AGAIN)?;
    if secrets.sign_in_required {
        return Err(SIGN_IN_AGAIN.into());
    }
    let renew = |secrets: &mut Secrets| -> Result<(), String> {
        let outcome = renew_secrets(ep, client, secrets, &|_| {});
        store.set(
            uuid,
            &serde_json::to_string(secrets).map_err(|e| e.to_string())?,
        )?;
        outcome
    };
    let renew_first =
        secrets.minecraft_expires_at <= now() + RENEW_BEFORE || secrets.minecraft_token.is_empty();
    if renew_first {
        renew(&mut secrets)?;
    }
    let mut current = verified_profile(ep, uuid, &secrets.minecraft_token);
    if matches!(current, Err(ServiceError::Unauthorized)) && !renew_first {
        renew(&mut secrets)?;
        current = verified_profile(ep, uuid, &secrets.minecraft_token);
    }
    let (mut profile, mut value) = current.map_err(|error| error.into_message(SIGN_IN_AGAIN))?;
    if !matches!(edit, Edit::Read) {
        modify(ep, &secrets.minecraft_token, &value, edit)?;
        let updated = profile_value(ep, &secrets.minecraft_token)
            .ok()
            .flatten()
            .and_then(|v| decode_profile(&v).ok().map(|account| (account, v)))
            .filter(|(account, _)| account.uuid == uuid)
            .ok_or("Minecraft.net saved the change. Refresh your account to see it here.")?;
        (profile, value) = updated;
    }
    let mut saved = Accounts::load_from(path);
    if saved
        .accounts
        .iter()
        .any(|account| account.uuid == uuid && *account != profile)
    {
        saved.update(profile);
        saved.save_to(path)?;
    }
    Ok(capes(&value))
}

fn verified_profile(
    ep: &Endpoints,
    uuid: &str,
    token: &str,
) -> Result<(Account, Value), ServiceError> {
    if token.is_empty() || !owns_game(ep, token)? {
        return Err(ServiceError::Other(
            "Minecraft.net changes require Minecraft: Java Edition ownership.".into(),
        ));
    }
    let profile = profile_value(ep, token)?.ok_or_else(|| {
        ServiceError::Other(
            "Create a Minecraft: Java Edition profile on Minecraft.net first.".into(),
        )
    })?;
    let account = decode_profile(&profile)?;
    if account.uuid != uuid {
        return Err(ServiceError::Other(OTHER_PROFILE.into()));
    }
    Ok((account, profile))
}

fn modify(ep: &Endpoints, token: &str, profile: &Value, edit: Edit) -> Result<(), String> {
    let request = |method, route: &str| {
        bearer(
            request_to(
                method,
                &format!("{}/minecraft/profile{route}", ep.minecraft),
            ),
            token,
        )
    };
    let service = "the Minecraft services";
    let (status, name) = match edit {
        Edit::Read => return Ok(()),
        Edit::Skin(path, model) => {
            let (boundary, bytes) = upload_skin(&path, model)?;
            let pending = request("POST", "/skins").set(
                "Content-Type",
                &format!("multipart/form-data; boundary={boundary}"),
            );
            (send(pending, Some(Body::Bytes(&bytes)), service)?.0, false)
        }
        Edit::ResetSkin => (
            send(request("DELETE", "/skins/active"), None, service)?.0,
            false,
        ),
        Edit::Cape(Some(id)) => {
            if !capes(profile).iter().any(|cape| cape.id == id) {
                return Err("Choose a cape from this account's Minecraft.net collection.".into());
            }
            (
                send(
                    request("PUT", "/capes/active"),
                    Some(Body::Json(json!({ "capeId": id }))),
                    service,
                )?
                .0,
                false,
            )
        }
        Edit::Cape(None) => (
            send(request("DELETE", "/capes/active"), None, service)?.0,
            false,
        ),
        Edit::Name(name) => {
            let name = name.trim();
            if !valid_offline_name(name) {
                return Err(
                    "Use 3–16 letters, digits or underscores for the Minecraft name.".into(),
                );
            }
            let route = format!("/name/{name}");
            let (status, availability) =
                send(request("GET", &format!("{route}/available")), None, service)?;
            write_status(status, true)?;
            match availability["status"].as_str() {
                Some("AVAILABLE") => {}
                Some("DUPLICATE") => return Err("That Minecraft name is taken.".into()),
                Some("NOT_ALLOWED") => return Err("Minecraft.net does not allow that name.".into()),
                _ => return Err("Could not check whether that Minecraft name is available.".into()),
            }
            (send(request("PUT", &route), None, service)?.0, true)
        }
    };
    write_status(status, name)
}

fn write_status(status: u16, name: bool) -> Result<(), String> {
    match status {
        200..=299 => Ok(()),
        401 => Err(SIGN_IN_AGAIN.into()),
        403 | 409 if name => Err("Minecraft.net did not allow the name change. Check your name change cooldown and try again.".into()),
        403 => Err("Minecraft.net refused this profile change.".into()),
        429 => Err("Too many profile requests. Wait a minute and try again.".into()),
        _ => Err("Minecraft.net could not complete the profile change.".into()),
    }
}

fn upload_skin(path: &Path, model: skins::Model) -> Result<(String, Vec<u8>), String> {
    const MAX_UPLOAD: u64 = 2 * 1024 * 1024;
    let mut png = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_UPLOAD + 1).read_to_end(&mut png))
        .map_err(|error| error.to_string())?;
    if png.len() as u64 > MAX_UPLOAD {
        return Err("Choose a skin PNG under 2 MiB.".into());
    }
    skins::read_skin(&png)?;
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let boundary = format!("Horizon{:032x}", u128::from_le_bytes(random));
    let mut bytes = format!(
        concat!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{model}\r\n",
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n",
            "Content-Type: image/png\r\n\r\n",
        ),
        boundary = boundary,
        model = model.name(),
    ).into_bytes();
    bytes.extend_from_slice(&png);
    bytes.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Ok((boundary, bytes))
}
