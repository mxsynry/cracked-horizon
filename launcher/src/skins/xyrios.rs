//! Imports the public downloads in the gallery linked by SKlauncher.
use super::{agent, normalise_png, read_limited, Model, RemoteLook, MAX_PNG};
use crate::i18n::tr;
use horizon_addresses::{XYRIOS_GALLERY, XYRIOS_TEXTURES};
use reqwest::Url;

const MAX_PAGE: u64 = 1 << 20;

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Skin,
    Cape,
}

fn kind(path: &str) -> Option<Item> {
    match path {
        "skins" => Some(Item::Skin),
        "capes" => Some(Item::Cape),
        _ => None,
    }
}

fn parse(link: &str) -> Option<(Url, Item, bool)> {
    let mut url = Url::parse(link.trim()).ok()?;
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let origin = url.origin().ascii_serialization();
    let path = url.path().trim_end_matches('/').to_owned();
    let (item, texture) = {
        let parts: Vec<_> = path.split('/').skip(1).collect();
        match (origin.as_str(), parts.as_slice()) {
            (XYRIOS_TEXTURES, [category, file])
                if file.strip_suffix(".png").is_some_and(|id| {
                    id.len() == 20 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
                }) =>
            {
                (kind(category)?, true)
            }
            (XYRIOS_GALLERY, ["minecraft", category, slug])
                if !slug.is_empty()
                    && slug.len() <= 80
                    && slug
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') =>
            {
                (kind(category)?, false)
            }
            _ => return None,
        }
    };
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    Some((url, item, texture))
}

fn download_link(page: &str, item: Item) -> Option<Url> {
    page.split("data-download-url-value=\"")
        .skip(1)
        .filter_map(|entry| entry.split_once('"'))
        .filter_map(|(link, _)| parse(link))
        .find_map(|(url, kind, texture)| (kind == item && texture).then_some(url))
}

fn get(url: &Url, limit: u64) -> Result<Vec<u8>, String> {
    let address = url.as_str();
    let response = agent(address)
        .get(address)
        .call()
        .map_err(|e| format!("{} {e}", tr("The gallery download failed.")))?;
    if response.status() != 200 {
        return Err(tr("The gallery download failed.").into());
    }
    read_limited(response, limit)
}

/// Accepts a public item page or its downloadable PNG. The game receives a validated local file.
pub fn fetch(link: &str, model: Model) -> Result<RemoteLook, String> {
    let (url, kind, is_texture) =
        parse(link).ok_or_else(|| tr("Paste a public Xyrios skin or cape link.").to_string())?;
    let url = if is_texture {
        url
    } else {
        let page = get(&url, MAX_PAGE)?;
        let page =
            std::str::from_utf8(&page).map_err(|_| tr("The gallery item could not be read."))?;
        download_link(page, kind)
            .ok_or_else(|| tr("This gallery item has no public PNG download.").to_string())?
    };
    let png = normalise_png(get(&url, MAX_PNG)?, kind == Item::Cape)?;
    Ok(match kind {
        Item::Skin => RemoteLook {
            skin: Some((png, model)),
            cape: None,
        },
        Item::Cape => RemoteLook {
            skin: None,
            cape: Some(png),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_uses_the_items_public_download_for_the_right_texture_type() {
        let (url, item, texture) =
            parse("https://xyrios.com/minecraft/capes/cold-shoulder/?from=share").unwrap();
        assert_eq!(
            url.as_str(),
            "https://xyrios.com/minecraft/capes/cold-shoulder"
        );
        assert!(!texture);
        let page = r#"
            <img src="https://cdn.xyrios.com/capes/12345678901234567890.png">
            <a data-download-url-value="https://cdn.xyrios.com/skins/12345678901234567891.png">
            <a data-download-url-value="https://cdn.xyrios.com/capes/12345678901234567892.png">
        "#;
        assert_eq!(
            download_link(page, item).unwrap().as_str(),
            "https://cdn.xyrios.com/capes/12345678901234567892.png"
        );
        assert!(
            parse("https://cdn.xyrios.com.example.org/skins/12345678901234567890.png").is_none()
        );
        assert!(parse("http://xyrios.com/minecraft/skins/12345678901234567890").is_none());
    }
}
