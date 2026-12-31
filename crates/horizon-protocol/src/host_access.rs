//! A supervised Horizon host can offer guest access alongside verified accounts.
//! This login query carries only the requested access and an optional display name.

pub const CHANNEL: &str = "horizon:host_access";
pub const OFFER: &[u8] = &[1];
pub const NICKNAME_PROPERTY: &str = "horizon:host_nickname";
pub const VERIFIED_PROPERTY: &str = "horizon:host_verified";
pub const NICKNAME_ENV: &str = "HORIZON_HOST_NICKNAME";

pub struct Choice<'a> {
    pub guest: bool,
    pub nickname: Option<&'a str>,
}

pub fn valid_nickname(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl<'a> Choice<'a> {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![u8::from(self.guest)];
        if let Some(nickname) = self.nickname.filter(|name| valid_nickname(name)) {
            out.extend_from_slice(nickname.as_bytes());
        }
        out
    }

    pub fn decode(bytes: &'a [u8]) -> Option<Self> {
        let (&kind, name) = bytes.split_first()?;
        if kind > 1 || name.len() > 16 {
            return None;
        }
        let name = std::str::from_utf8(name).ok()?;
        if !name.is_empty() && !valid_nickname(name) {
            return None;
        }
        Some(Self {
            guest: kind == 1,
            nickname: (!name.is_empty()).then_some(name),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_choice_contains_only_guest_status_and_a_valid_nickname() {
        let payload = Choice {
            guest: false,
            nickname: Some("River"),
        }
        .encode();
        let account = Choice::decode(&payload).unwrap();
        assert!(!account.guest);
        assert_eq!(account.nickname, Some("River"));
        let guest = Choice::decode(&[1]).unwrap();
        assert!(guest.guest);
        assert_eq!(guest.nickname, None);
        assert!(Choice::decode(b"\x00wrong/name").is_none());
        assert!(Choice::decode(b"\x01234567890123456789").is_none());
        assert!(Choice::decode(&[2]).is_none());
    }
}
