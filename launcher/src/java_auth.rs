//! Yggdrasil accounts for Java instances. Credentials are sent only to the chosen HTTPS service;
//! the password is discarded after sign-in, and tokens stay in the launcher's secret store.

use crate::account::{self, SecretStore};
use crate::java_launch::Player;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

pub const ELY_AUTH_BASE: &str = "https://authserver.ely.by/auth";
pub const ELY_AGENT: &str = "ely.by";
const INJECTOR_URL: &str = "https://github.com/yushijinhun/authlib-injector/releases/download/v1.2.8/authlib-injector-1.2.8.jar";
const INJECTOR_SHA256: &str = "9c7f4343e6c82034958ffb48c14a2cb0c85928be7283103ce17da00c6d5a7b10";
const INJECTOR_FILE: &str = "authlib-injector-1.2.8.jar";

/// Public instance metadata. In particular, this has no password or access token.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomAuth {
    pub auth_base: String,
    pub agent_server: String,
    pub name: String,
    pub uuid: String,
}

#[derive(Serialize, Deserialize)]
struct Session {
    access_token: String,
    client_token: String,
}

fn key(instance_id: &str) -> String {
    format!("java-auth:{instance_id}")
}

/// A secure Yggdrasil endpoint. Loopback HTTP is useful for a locally hosted service.
pub fn endpoint(raw: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(raw).map_err(|_| "Enter a valid authentication URL.")?;
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if (url.scheme() != "https" && !(url.scheme() == "http" && loopback))
        || url.username() != ""
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "Authentication needs an HTTPS URL without credentials or a query (or loopback HTTP)."
                .into(),
        );
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

/// Defaults to the usual authlib-injector `authserver` route; callers may choose another.
pub fn auth_base(server: &str, override_base: Option<&str>) -> Result<String, String> {
    let server = endpoint(server)?;
    match override_base {
        Some(base) => endpoint(base),
        None => Ok(format!("{server}/authserver")),
    }
}

fn profile(value: &Value) -> Result<(String, String), String> {
    let selected = &value["selectedProfile"];
    let name = selected["name"]
        .as_str()
        .filter(|n| !n.is_empty() && n.len() <= 32)
        .ok_or("The authentication server returned no selected player name.")?;
    let raw = selected["id"]
        .as_str()
        .ok_or("The authentication server returned no player UUID.")?;
    let uuid: String = raw.chars().filter(|c| *c != '-').collect();
    if uuid.len() != 32 || !uuid.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("The authentication server returned an invalid player UUID.".into());
    }
    Ok((name.to_owned(), uuid.to_ascii_lowercase()))
}

fn response(value: &Value) -> Result<(Session, String, String), String> {
    let access_token = value["accessToken"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("The authentication server returned no access token.")?;
    let client_token = value["clientToken"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or("The authentication server returned no client token.")?;
    let (name, uuid) = profile(value)?;
    Ok((
        Session {
            access_token: access_token.to_owned(),
            client_token: client_token.to_owned(),
        },
        name,
        uuid,
    ))
}

fn post(url: &str, body: Value) -> Result<Value, String> {
    let agent = crate::proxy::agent(
        ureq::AgentBuilder::new()
            .user_agent(&format!("horizon-launcher/{}", crate::backend::VERSION))
            .timeout(Duration::from_secs(20))
            .timeout_connect(Duration::from_secs(10)),
        url,
    )
    .build();
    let result = agent
        .post(url)
        .set("Accept", "application/json")
        .send_json(body);
    let response = match result {
        Ok(response) => response,
        Err(ureq::Error::Status(401 | 403, _)) => {
            return Err("The authentication server rejected this sign-in. Check the password or sign in again.".into());
        }
        Err(ureq::Error::Status(code, _)) => {
            return Err(format!("The authentication server answered {code}."));
        }
        Err(ureq::Error::Transport(_)) => {
            return Err("Could not reach the authentication server.".into());
        }
    };
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the authentication server's answer.")?;
    if bytes.len() > 1024 * 1024 {
        return Err("The authentication server's answer is too large.".into());
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| "The authentication server returned invalid JSON.".into())
}

fn save(store: &dyn SecretStore, instance_id: &str, session: &Session) -> Result<(), String> {
    let value = serde_json::to_string(session).map_err(|_| "Could not encode the Java sign-in.")?;
    store.set(&key(instance_id), &value)
}

/// Authenticate one instance against Ely.by or a configured Yggdrasil server.
pub fn sign_in(
    instance_id: &str,
    auth_base: &str,
    agent_server: &str,
    username: &str,
    password: &str,
    store: &dyn SecretStore,
) -> Result<CustomAuth, String> {
    let _operation = account::session::lock(store)?;
    let auth_base = endpoint(auth_base)?;
    let agent_server = if agent_server == ELY_AGENT {
        ELY_AGENT.to_owned()
    } else {
        endpoint(agent_server)?
    };
    if username.trim().is_empty() || password.is_empty() {
        return Err("Enter the account name and password.".into());
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|_| "Could not create a client token.")?;
    let client_token = random
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let value = post(
        &format!("{auth_base}/authenticate"),
        json!({"agent": {"name": "Minecraft", "version": 1}, "username": username, "password": password, "clientToken": client_token}),
    )?;
    let (session, name, uuid) = response(&value)?;
    if session.client_token != client_token {
        return Err("The authentication server changed the client token.".into());
    }
    save(store, instance_id, &session)?;
    Ok(CustomAuth {
        auth_base,
        agent_server,
        name,
        uuid,
    })
}

/// Refresh before playing; a rejected token requires a new password, which was never stored.
pub fn player(instance_id: &str, auth: &CustomAuth) -> Result<Player, String> {
    player_with(instance_id, auth, account::store())
}

fn player_with(
    instance_id: &str,
    auth: &CustomAuth,
    store: &dyn SecretStore,
) -> Result<Player, String> {
    let _operation = account::session::lock(store)?;
    let auth_base = endpoint(&auth.auth_base)?;
    if auth.agent_server != ELY_AGENT {
        endpoint(&auth.agent_server)?;
    }
    let value = store
        .get(&key(instance_id))?
        .ok_or("This Java instance needs its account sign-in again.")?;
    let session: Session = serde_json::from_str(&value)
        .map_err(|_| "The saved Java sign-in is damaged. Sign in again.")?;
    let value = post(
        &format!("{auth_base}/refresh"),
        json!({"accessToken": session.access_token, "clientToken": session.client_token}),
    )?;
    let (fresh, name, uuid) = response(&value)?;
    if uuid != auth.uuid || fresh.client_token != session.client_token {
        return Err(
            "The authentication server returned a different account. Sign in again.".into(),
        );
    }
    save(store, instance_id, &fresh)?;
    Ok(Player {
        name,
        uuid,
        token: fresh.access_token,
        xuid: String::new(),
        user_type: "mojang",
    })
}

pub fn forget(instance_id: &str) -> Result<(), String> {
    let store = account::store();
    let _operation = account::session::lock(store)?;
    store.delete(&key(instance_id))
}

/// Fetch the official injector jar only when needed, and verify the pinned SHA-256 each time.
pub fn injector() -> Result<PathBuf, String> {
    let dir = crate::backend::data_dir().join("java-auth");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(INJECTOR_FILE);
    let valid = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes)) == INJECTOR_SHA256;
    if fs::read(&path).is_ok_and(|bytes| valid(&bytes)) {
        return Ok(path);
    }
    let mut bytes = Vec::new();
    crate::backend::get(INJECTOR_URL)?
        .into_reader()
        .take(2 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read authlib-injector: {e}"))?;
    if !valid(&bytes) {
        return Err("The authlib-injector download did not match its pinned SHA-256.".into());
    }
    let mut temporary =
        tempfile::NamedTempFile::new_in(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    use std::io::Write;
    temporary.write_all(&bytes).map_err(|e| e.to_string())?;
    if fs::read(&path).is_ok_and(|bytes| valid(&bytes)) {
        return Ok(path);
    }
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    temporary.persist(&path).map_err(|e| e.error.to_string())?;
    Ok(path)
}

#[cfg(test)]
#[path = "java_auth/tests.rs"]
mod tests;
