//! Looks explicitly imported by this client. No lookups of remote usernames.
use horizon_client::skins::{base64_decode, process_cape, process_legacy_skin};
use std::{collections::HashMap, io::Read, sync::OnceLock};

pub(super) struct Look {
    pub skin: Option<Vec<u8>>,
    pub cape: Option<Vec<u8>>,
    pub slim: bool,
}

pub(super) fn all() -> &'static HashMap<u128, Look> {
    static LOOKS: OnceLock<HashMap<u128, Look>> = OnceLock::new();
    LOOKS.get_or_init(|| load().unwrap_or_default())
}

fn load() -> Option<HashMap<u128, Look>> {
    let path = std::env::var_os("HORIZON_FRIEND_LOOKS")?;
    let mut data = Vec::new();
    const LIMIT: u64 = 8 * 1024 * 1024;
    std::fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() as u64 > LIMIT {
        return None;
    }
    parse(&data)
}

fn parse(data: &[u8]) -> Option<HashMap<u128, Look>> {
    let list: Vec<serde_json::Value> = serde_json::from_slice(data).ok()?;
    let mut result = HashMap::new();
    for friend in list {
        let (Some(name), Some(look)) = (friend["name"].as_str(), friend.get("look")) else {
            continue;
        };
        if !(3..=16).contains(&name.len())
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let skin = look["skin"].as_str().and_then(|s| pixels(s, false));
        let cape = look["cape"].as_str().and_then(|s| pixels(s, true));
        if skin.is_some() || cape.is_some() {
            let key = horizon_protocol::crypto::offline_uuid(name);
            result.insert(
                key,
                Look {
                    skin,
                    cape,
                    slim: look["model"] == "slim",
                },
            );
        }
    }
    Some(result)
}

fn pixels(text: &str, cape: bool) -> Option<Vec<u8>> {
    if text.len() > 48 * 1024 {
        return None;
    }
    let bytes = base64_decode(text)?;
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    if !matches!(
        (cape, w, h),
        (true, 64, 32) | (true, 22, 17) | (false, 64, 32 | 64)
    ) {
        return None;
    }
    let (w, h, rgba) = horizon_client::hud::decode_bytes(&bytes).ok()?;
    if cape {
        process_cape(w, h, &rgba)
    } else {
        process_legacy_skin(w, h, &rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_look_matches_only_the_exact_offline_name() {
        fn image(height: u32) -> String {
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 64, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&vec![255; 64 * height as usize * 4])
                .unwrap();
            horizon_client::lan::base64(&bytes)
        }
        let friends = serde_json::json!([{
            "name": "SkyRiver", "address": "example.org",
            "look": {"skin":image(64), "cape":image(32), "model":"slim"}
        }]);
        let looks = parse(&serde_json::to_vec(&friends).unwrap()).unwrap();
        let look = &looks[&horizon_protocol::crypto::offline_uuid("SkyRiver")];
        assert!(look.slim);
        assert_eq!(look.skin.as_ref().unwrap().len(), 64 * 64 * 4);
        let cape = look.cape.as_ref().unwrap();
        assert_eq!(cape.len(), 64 * 64 * 4);
        assert_eq!(&cape[..4], &[255; 4]);
        assert_eq!(&cape[64 * 32 * 4..][..4], &[0; 4]);
        assert!(!looks.contains_key(&horizon_protocol::crypto::offline_uuid("skyriver")));
    }

    #[test]
    fn bad_or_absent_looks_are_never_used() {
        assert!(
            parse(br#"[{"name":"Skye"},{"name":"Rowan","look":{"skin":"garbage"}}]"#)
                .unwrap()
                .is_empty()
        );
        assert!(pixels(&"a".repeat(50000), false).is_none());
    }
}
