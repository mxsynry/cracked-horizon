//! Signing a client in for the game: the proxy does the login the game would do in online mode, since only
//! the side that ran it knows the connection's encryption key (the same exchange as the game's
//! lan/conn.rs, without a connection to the account service's other endpoints).

use super::wire::{
    Connection, RsaPrivateKey, login, offline_uuid, random_bytes, server_hash, translated_json,
};
use horizon_platform::protocol::host_access::{self, Choice, NICKNAME_PROPERTY};
use std::{
    io::Read as _,
    sync::Mutex,
    time::{Duration, Instant},
};

/// The account service's discovery document; `HORIZON_API_DISCOVERY` names another one, as the game's does.
const DISCOVERY: &str = "https://discovery.minecraftservices.com/minecraft/client";

/// How long the verify endpoint from the discovery document is kept: every login would otherwise fetch the
/// document again, doubling the calls to the account service.
const DISCOVERY_TTL: Duration = Duration::from_secs(300);

/// The verify endpoint last found, with the discovery URL it came from and when.
static VERIFY_ENDPOINT: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);

/// Who is joining, as the account service (or the offline name) says.
pub struct Profile {
    pub uuid: u128,
    pub name: String,
    pub properties: Vec<login::Property>,
}

/// Online mode's key pair, made once.
pub struct Keys {
    key: RsaPrivateKey,
    public_der: Vec<u8>,
}

impl Keys {
    pub fn generate() -> Result<Self, String> {
        let key = RsaPrivateKey::generate(1024)
            .map_err(|e| format!("Failed to generate key pair: {e}"))?;
        Ok(Self {
            public_der: key.public_der(),
            key,
        })
    }
}

/// A name the login accepts: what `ServerLoginPacketListenerImpl.isValidUsername` does.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 16 && name.chars().all(|c| c > ' ' && c < '\u{7f}')
}

pub fn offer_guest_access(c: &mut Connection) -> Result<Option<Vec<u8>>, String> {
    const TRANSACTION: i32 = 0;
    let e = |e: super::wire::Error| e.to_string();
    c.send(
        &login::Clientbound::CustomQuery(login::CustomQuery {
            transaction: TRANSACTION,
            channel: host_access::CHANNEL.into(),
            data: host_access::OFFER.to_vec(),
        })
        .encode(),
    )
    .map_err(e)?;
    let (id, payload) = c.recv().map_err(e)?;
    match login::Serverbound::decode(id, &payload).map_err(e)? {
        login::Serverbound::CustomQueryAnswer(answer) if answer.transaction == TRANSACTION => {
            Ok(answer.payload)
        }
        _ => Err("Expected the Horizon host access response".into()),
    }
}

/// The profile of `name`: offline, or after the encryption request and the account service's answer.
/// `Ok(Err(json))` is a refusal to show the client.
pub fn profile(
    c: &mut Connection,
    keys: Option<&Keys>,
    name: &str,
    choice: Option<Choice<'_>>,
    guest_host: bool,
) -> Result<Result<Profile, String>, String> {
    let e = |e: super::wire::Error| e.to_string();
    let Some(keys) = keys else {
        return Ok(Ok(Profile {
            uuid: offline_uuid(name),
            name: name.to_owned(),
            properties: Vec::new(),
        }));
    };
    let authenticate = choice.as_ref().is_none_or(|choice| !choice.guest);
    let mut challenge = [0u8; 4];
    random_bytes(&mut challenge).map_err(e)?;
    c.send(
        &login::Clientbound::Hello(login::Hello {
            server_id: String::new(),
            public_key: keys.public_der.clone(),
            challenge: challenge.to_vec(),
            should_authenticate: authenticate,
        })
        .encode(),
    )
    .map_err(e)?;
    let (id, payload) = c.recv().map_err(e)?;
    let key = match login::Serverbound::decode(id, &payload).map_err(e)? {
        login::Serverbound::Key(k) => k,
        _ => return Err("Unexpected packet during login".into()),
    };
    if keys.key.decrypt(&key.challenge).ok().as_deref() != Some(&challenge[..]) {
        return Err("Protocol error".into());
    }
    let secret: [u8; 16] = keys
        .key
        .decrypt(&key.key)
        .ok()
        .and_then(|s| s.try_into().ok())
        .ok_or("Protocol error")?;
    c.enable_encryption(&secret);
    let lookup_name = choice.as_ref().and_then(|choice| choice.nickname);
    if !authenticate {
        return Ok(Ok(guest_profile(
            lookup_name.unwrap_or(name),
            public_texture,
        )));
    }
    let digest = server_hash("", &secret, &keys.public_der);
    Ok(match has_joined(name, &digest) {
        Ok(Some(profile)) if guest_host => Ok(verified_profile(profile, lookup_name)),
        Ok(Some(profile)) => Ok(profile),
        Ok(None) if choice.is_some() => {
            Ok(guest_profile(lookup_name.unwrap_or(name), public_texture))
        }
        Ok(None) => Err(translated_json(
            "multiplayer.disconnect.unverified_username",
            "Failed to verify username!",
        )),
        Err(_) => Err(translated_json(
            "multiplayer.disconnect.authservers_down",
            "Authentication servers are down. Please try again later, sorry!",
        )),
    })
}

fn verified_profile(mut profile: Profile, nickname: Option<&str>) -> Profile {
    profile.properties.retain(|property| {
        !matches!(
            property.name.as_str(),
            NICKNAME_PROPERTY | host_access::VERIFIED_PROPERTY
        )
    });
    if let Some(nickname) = nickname.filter(|name| !name.eq_ignore_ascii_case(&profile.name))
        && profile.properties.len() < 16
    {
        profile
            .properties
            .push(display_property(format!("~{nickname}")));
    }
    if profile.properties.len() < 16 {
        profile.properties.push(login::Property {
            name: host_access::VERIFIED_PROPERTY.into(),
            value: "true".into(),
            signature: None,
        });
    }
    profile
}

fn guest_profile(name: &str, texture: impl FnOnce(&str) -> Option<login::Property>) -> Profile {
    let uuid = offline_uuid(&format!("HorizonGuest:{}", name.to_ascii_lowercase()));
    let mut properties = Vec::new();
    if let Some(look) = texture(name) {
        properties.push(look);
    }
    properties.push(display_property(format!("{name} (guest)")));
    Profile {
        uuid,
        // The real profile name is reserved for a verified login. The guest's name is shown in chat and Tab.
        name: format!("~{:015x}", uuid & 0x0fff_ffff_ffff_ffff),
        properties,
    }
}

fn display_property(value: String) -> login::Property {
    login::Property {
        name: NICKNAME_PROPERTY.into(),
        value,
        signature: None,
    }
}

fn public_texture(name: &str) -> Option<login::Property> {
    if !host_access::valid_nickname(name) {
        return None;
    }
    let public_api = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(3))
        .redirects(0)
        .build();
    let lookup: serde_json::Value = serde_json::from_reader(
        public_api
            .get(&format!("{}{name}", horizon_addresses::MOJANG_PROFILES))
            .call()
            .ok()?
            .into_reader()
            .take(4096),
    )
    .ok()?;
    let id = lookup["id"].as_str()?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let url = format!(
        "{}{id}?unsigned=false",
        horizon_addresses::MOJANG_PUBLIC_PROFILE
    );
    let mut body = String::new();
    public_api
        .get(&url)
        .call()
        .ok()?
        .into_reader()
        .take(65_536)
        .read_to_string(&mut body)
        .ok()?;
    let profile = parse_joined(&body)?;
    if profile.uuid != u128::from_str_radix(id, 16).ok()? {
        return None;
    }
    profile
        .properties
        .into_iter()
        .find(|p| p.name == "textures" && p.signature.is_some())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .build()
}

fn discovery_url() -> String {
    std::env::var("HORIZON_API_DISCOVERY")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| DISCOVERY.to_owned())
}

/// The session service's verify endpoint, from the discovery document at `discovery` (kept for a while).
fn verify_endpoint(discovery: &str) -> Result<String, String> {
    // The lock is not held over the request: logins must not queue behind a slow account service.
    if let Some((from, url, at)) = VERIFY_ENDPOINT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        && from == discovery
        && at.elapsed() < DISCOVERY_TTL
    {
        return Ok(url.clone());
    }
    let doc: serde_json::Value = agent()
        .get(discovery)
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))?;
    let url = doc
        .pointer("/discovery/session/endpoints/verify/uri")
        .and_then(|u| u.as_str())
        .ok_or("no session verify endpoint")?
        .to_owned();
    *VERIFY_ENDPOINT.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((discovery.to_owned(), url.clone(), Instant::now()));
    Ok(url)
}

/// HasJoinedMinecraftServer: `Ok(None)` when the player did not join with this hash.
fn has_joined(name: &str, hash: &str) -> Result<Option<Profile>, String> {
    has_joined_via(&discovery_url(), name, hash)
}

fn has_joined_via(discovery: &str, name: &str, hash: &str) -> Result<Option<Profile>, String> {
    let url = verify_endpoint(discovery)?;
    let url = url.as_str();
    let separator = if url.contains('?') { '&' } else { '?' };
    let query = format!("username={}&serverId={}", encode(name), encode(hash));
    match agent().get(&format!("{url}{separator}{query}")).call() {
        Ok(response) => Ok(parse_joined(&response.into_string().unwrap_or_default())),
        Err(ureq::Error::Status(204 | 403 | 404, _)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => {
                out.push(char::from(b))
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The answer: `id` (a UUID without dashes), `name` and `properties`. The name is the account's.
pub fn parse_joined(body: &str) -> Option<Profile> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let id = v.get("id")?.as_str()?;
    let uuid = u128::from_str_radix(&id.replace('-', ""), 16).ok()?;
    let properties = v
        .get("properties")
        .and_then(|p| p.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(login::Property {
                name: p.get("name")?.as_str()?.to_owned(),
                value: p.get("value")?.as_str()?.to_owned(),
                signature: p
                    .get("signature")
                    .and_then(|s| s.as_str())
                    .map(str::to_owned),
            })
        })
        .collect();
    Some(Profile {
        uuid,
        name: v.get("name")?.as_str()?.to_owned(),
        properties,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nicknames_keep_verified_profiles_and_guests_only_receive_public_looks() {
        let textures = login::Property {
            name: "textures".into(),
            value: "skin-and-cape".into(),
            signature: Some("signature".into()),
        };
        let profile = verified_profile(
            Profile {
                uuid: 42,
                name: "Sky".into(),
                properties: vec![textures.clone()],
            },
            Some("River"),
        );
        assert_eq!((profile.uuid, profile.name.as_str()), (42, "Sky"));
        assert_eq!(profile.properties[0].value, "skin-and-cape");
        assert_eq!(
            profile.properties[0].signature.as_deref(),
            Some("signature")
        );
        assert_eq!(profile.properties[1].value, "~River");
        assert_eq!(profile.properties[2].name, host_access::VERIFIED_PROPERTY);

        let guest = guest_profile("River", |name| {
            assert_eq!(name, "River");
            Some(textures)
        });
        assert_ne!(guest.uuid, profile.uuid);
        assert_ne!(guest.uuid, offline_uuid("River"));
        assert_eq!(guest.uuid, guest_profile("river", |_| None).uuid);
        assert_ne!(guest.name, "River");
        assert_eq!(guest.properties[0].value, "skin-and-cape");
        assert_eq!(guest.properties[1].value, "River (guest)");
    }

    #[test]
    fn the_account_service_answer_gives_the_real_uuid_name_and_skin() {
        let body = r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch","properties":[{"name":"textures","value":"e30=","signature":"s"}]}"#;
        let p = parse_joined(body).unwrap();
        assert_eq!(p.uuid, 0x069a79f444e94726a5befca90e38aaf5);
        assert_eq!(p.name, "Notch");
        assert_eq!(p.properties.len(), 1);
        assert_eq!(p.properties[0].signature.as_deref(), Some("s"));
        assert!(parse_joined("{}").is_none());
    }

    #[test]
    fn logins_share_one_fetch_of_the_discovery_document() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let fetches = std::sync::Arc::new(AtomicUsize::new(0));
        let counted = fetches.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut request = [0u8; 2048];
                let n = stream.read(&mut request).unwrap();
                let (status, body) = if request[..n].starts_with(b"GET /discovery") {
                    counted.fetch_add(1, Ordering::SeqCst);
                    let doc = format!(
                        r#"{{"discovery":{{"session":{{"endpoints":{{"verify":{{"uri":"http://127.0.0.1:{port}/verify"}}}}}}}}}}"#
                    );
                    ("200 OK", doc)
                } else {
                    ("204 No Content", String::new())
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let discovery = format!("http://127.0.0.1:{port}/discovery");
        for i in 0..5 {
            // The stub answers 204: the player did not join with this hash.
            assert!(
                has_joined_via(&discovery, &format!("Player{i}"), "00")
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(fetches.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn names_are_what_the_game_accepts() {
        assert!(valid_name("Steve_01"));
        assert!(!valid_name(""));
        assert!(!valid_name("a name"));
        assert!(!valid_name("seventeen_chars_xx"));
    }
}
