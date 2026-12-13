//! Reusable looks. Library files are independent of equipped profiles.
use super::*;
use image::{Rgba, RgbaImage};
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct Entry {
    pub title: String,
    pub cape: bool,
    pub model: Model,
    source: Source,
}

#[derive(Clone)]
enum Source {
    Design(usize, usize),
    File(PathBuf),
}

pub const PALETTES: [(&str, [u32; 4]); 6] = [
    ("Lagoon", [0x0f203d, 0x155179, 0x27c7bd, 0xceffdd]),
    ("Solstice", [0x351939, 0x994154, 0xff8440, 0xffef99]),
    ("Iris", [0x191434, 0x55419c, 0xbb83ff, 0xffdcff]),
    ("Grove", [0x102d32, 0x26634b, 0x9ac449, 0xffe1a8]),
    ("Glacier", [0x18273d, 0x456996, 0x92dbff, 0xf2ffff]),
    ("Cherry", [0x361831, 0x852b55, 0xf5648b, 0xffddd2]),
];

pub fn color(rgb: u32) -> Rgba<u8> {
    Rgba([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255])
}

pub fn entries(dir: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    for file in std::fs::read_dir(dir.join("library"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if !file.file_type().is_ok_and(|ty| ty.is_file()) {
            continue;
        }
        let path = file.path();
        let Some(stem) = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix(".png"))
        else {
            continue;
        };
        let mut parts = stem.splitn(3, '-');
        let (Some(kind), Some(hash), Some(label)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if !matches!(kind, "cape" | "classic" | "slim")
            || hash.len() != 64
            || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            continue;
        }
        entries.push(Entry {
            title: label.to_owned(),
            cape: kind == "cape",
            model: if kind == "slim" {
                Model::Slim
            } else {
                Model::Classic
            },
            source: Source::File(path),
        });
    }
    entries.sort_by_key(|e| e.title.to_ascii_lowercase());
    for (palette, (title, _)) in PALETTES.iter().enumerate() {
        for (cape, styles) in [
            (false, ["Pilot", "Scout", "Keeper"]),
            (true, ["Comet", "Prism", "Peaks"]),
        ] {
            for (style, suffix) in styles.iter().enumerate() {
                entries.push(Entry {
                    title: format!("{title} {suffix}"),
                    cape,
                    model: Model::Classic,
                    source: Source::Design(palette, style),
                });
            }
        }
    }
    entries
}

pub fn remember(
    dir: &Path,
    name: &str,
    label: &str,
    look: &Look,
    cape: bool,
) -> Result<(), String> {
    if !safe_local_name(name) {
        return Err("Invalid player name.".into());
    }
    let files = files(dir, name);
    let bytes = read_png(if cape { &files.1 } else { &files.0 }, cape)?;
    let kind = if cape { "cape" } else { look.model.name() };
    let hash = format!("{:x}", Sha256::digest(&bytes));
    let library = dir.join("library");
    std::fs::create_dir_all(&library).map_err(|e| e.to_string())?;
    let safe: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
        .take(32)
        .collect();
    let safe = if safe.trim().is_empty() {
        name
    } else {
        safe.trim()
    };
    keep_bytes(&library.join(format!("{kind}-{hash}-{safe}.png")), &bytes)
}

fn read_png(path: &Path, cape: bool) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_PNG + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_PNG {
        return Err("That PNG exceeds 2 MiB.".into());
    }
    normalise_png(data, cape)
}

impl Entry {
    fn bytes(&self) -> Result<Vec<u8>, String> {
        match &self.source {
            Source::Design(palette, style) => {
                encode(&design(PALETTES[*palette].1, *style, self.cape))
            }
            Source::File(path) => read_png(path, self.cape),
        }
    }

    pub fn preview(&self) -> Result<Vec<[u8; 4]>, String> {
        let bytes = self.bytes()?;
        if self.cape {
            Ok(cape_front(&read_cape(&bytes)?))
        } else {
            Ok(front(&read_skin(&bytes)?, self.model))
        }
    }

    pub fn equip(&self, dir: &Path, name: &str, look: &Look) -> Result<Look, String> {
        let data = self.bytes()?;
        let remote = if self.cape {
            RemoteLook {
                skin: None,
                cape: Some(data),
            }
        } else {
            RemoteLook {
                skin: Some((data, self.model)),
                cape: None,
            }
        };
        keep_remote(dir, name, &remote, look)
    }
}

fn design(palette: [u32; 4], style: usize, cape: bool) -> RgbaImage {
    let [dark, mid, bright, light] = palette.map(color);
    if cape {
        let mut png = RgbaImage::from_pixel(64, 32, dark);
        for y in 0..16u32 {
            for x in 0..10u32 {
                let dx = (2 * x).abs_diff(9);
                let diamond = dx + (2 * y).abs_diff(13);
                let pixel = match style {
                    0 if (x == 6 && (1..=7).contains(&y)) || (y == 4 && (3..=8).contains(&x)) => {
                        light
                    }
                    0 if (6..=13).contains(&y) && (x + y).abs_diff(11) <= 1 => bright,
                    1 if diamond <= 4 => light,
                    1 if (8..=10).contains(&diamond) => bright,
                    2 if y == 5 + dx / 2 => light,
                    2 if y >= 6 + dx / 2 && y < 11 + dx / 2 => bright,
                    _ if y >= 14 || dx == 9 => bright,
                    _ if (x * 17 + y * 5) % 29 == 1 => light,
                    _ if y > 9 || (x + y) % 5 == 0 => mid,
                    _ => dark,
                };
                png.put_pixel(x + 1, y + 1, pixel);
                png.put_pixel(21 - x, y + 1, pixel);
            }
        }
        return png;
    }
    let mut png = RgbaImage::new(64, 64);
    // Fill complete cube nets so both sides, the back and the soles match the front.
    for (ox, oy, width, part) in [
        (0, 0, 32, 0),
        (16, 16, 24, 1),
        (40, 16, 16, 2),
        (32, 48, 16, 2),
        (0, 16, 16, 3),
        (16, 48, 16, 3),
    ] {
        for y in 0..16u32 {
            for x in 0..width {
                let paint = match (part, y) {
                    (0, 0..=7) => mid,
                    (0, 8 | 15) => bright,
                    (1, 4 | 5) | (2, 5 | 11) | (3, 13) => bright,
                    (1, 13 | 14) | (2, 12..=15) | (3, 14..=15) => dark,
                    (1, _) | (2, _) => mid,
                    _ if x % 4 == 0 => mid,
                    _ => dark,
                };
                png.put_pixel(ox + x, oy + y, paint);
            }
        }
    }
    for y in 0..8u32 {
        for x in 0..8u32 {
            let dx = (2 * x).abs_diff(7);
            let face = match style {
                0 if y == 3 && dx <= 5 => light,
                0 if y == 4 && dx <= 5 => bright,
                1 if (y == 3 || y == 4) && dx == 3 => light,
                1 if y >= 6 && dx <= 5 => bright,
                2 if dx == 3 && y == 4 => light,
                2 if dx + y == 5 || (dx == 1 && y <= 2) => bright,
                _ if dx == 7 || y == 0 || y == 7 => mid,
                _ => dark,
            };
            png.put_pixel(8 + x, 8 + y, face);
            if y == 0 || (dx == 7 && y < 4) {
                png.put_pixel(40 + x, 8 + y, bright);
            }
            let mark = match style {
                0 => x == 3 || x == 4 || y == 1,
                1 => y == 5 - dx / 2 || y == 6 - dx / 2,
                _ => dx + (2 * y).abs_diff(7) == 6,
            };
            if mark {
                png.put_pixel(20 + x, 21 + y, if y == 4 { light } else { bright });
            }
        }
    }
    png
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_round_trips_both_slots_across_profiles() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let items = entries(dir);
        let mut unique = std::collections::HashSet::new();
        for item in &items {
            assert!(unique.insert(item.preview().unwrap()));
        }
        assert_eq!(unique.len(), 36);
        let look = items[0].equip(dir, "PlayerOne", &Look::default()).unwrap();
        let look = items[3].equip(dir, "PlayerOne", &look).unwrap();
        assert!(look.skin && look.cape);
        remember(dir, "PlayerOne", "../../Winter", &look, false).unwrap();
        forget(dir, "PlayerOne");
        let saved = &entries(dir)[0];
        assert_eq!(saved.title, "Winter");
        let restored = saved.equip(dir, "PlayerTwo", &Look::default()).unwrap();
        assert!(restored.skin && !restored.cape);
        assert_eq!(saved.preview().unwrap(), items[0].preview().unwrap());
    }
}
