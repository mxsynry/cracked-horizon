//! Local wardrobe designs and imported items. An equipped file is a copy, never the collection.
use crate::skins::catalog::{color, PALETTES};
use base64::Engine;
use horizon_cosmetics::{Item, Slot};
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Arc, OnceLock},
};

#[derive(Clone)]
pub struct Style {
    pub label: String,
    pub item: Arc<Item>,
    data: Arc<[u8]>,
}

pub fn slot_name(slot: Slot) -> &'static str {
    match slot {
        Slot::Head => "head",
        Slot::Back => "back",
        Slot::Shoulder => "shoulder",
        Slot::Torso => "torso",
        Slot::NameTag => "name_tag",
        Slot::Companion => "companion",
        Slot::Trail => "trail",
        Slot::Aura => "aura",
        Slot::Emote => "emote",
    }
}

fn filename(item: &Item) -> String {
    match item.slot {
        Slot::Emote => format!("emote-{}.json", item.id),
        Slot::NameTag => "nametag.json".into(),
        slot => format!("{}.json", slot_name(slot)),
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("Missing collection folder.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

fn collect(dir: &Path, item: &Item, bytes: &[u8]) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let file = format!("{}-{:x}.json", item.id, Sha256::digest(bytes));
    write(&dir.join("collection").join(file), bytes)
}

pub fn import(dir: &Path, path: &Path) -> Result<String, String> {
    let (item, bytes) = horizon_cosmetics::local::read(path)?;
    collect(dir, &item, &bytes)?;
    let id = item.id.clone();
    let style = Style {
        label: id.clone(),
        item: Arc::new(item),
        data: bytes.into(),
    };
    equip(dir, slot_name(style.item.slot), Some(&style))?;
    Ok(id)
}

/// Preserve files imported with earlier launchers before changing an occupied slot.
pub fn equip(dir: &Path, slot: &str, chosen: Option<&Style>) -> Result<(), String> {
    if chosen.is_some_and(|s| slot_name(s.item.slot) != slot) {
        return Err("Wrong cosmetic slot.".into());
    }
    let Some(target) = chosen.map(|s| filename(&s.item)).or_else(|| {
        horizon_cosmetics::local::outfit(dir)
            .iter()
            .find(|i| slot_name(i.slot) == slot)
            .map(|i| filename(i))
    }) else {
        return Ok(());
    };
    let path = dir.join(target);
    if path.is_file() {
        let (old, data) = horizon_cosmetics::local::read(&path)?;
        if !designs().iter().any(|s| s.data.as_ref() == data) {
            collect(dir, &old, &data)?;
        }
    }
    if let Some(style) = chosen {
        write(&path, &style.data)
    } else if path.is_file() {
        fs::remove_file(path).map_err(|e| e.to_string())
    } else {
        Err(
            "This item came from a custom file. Move it out of the outfit folder to remove it."
                .into(),
        )
    }
}

pub fn collection(dir: &Path) -> Vec<Style> {
    let mut list = designs().to_vec();
    let mut paths: Vec<_> = fs::read_dir(dir.join("collection"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|ty| ty.is_file()))
        .map(|e| e.path())
        .collect();
    paths.sort();
    for path in paths {
        let Ok((item, data)) = horizon_cosmetics::local::read(&path) else {
            continue;
        };
        if item.slot != Slot::Emote {
            list.push(Style {
                label: item.id.replace('_', " "),
                item: Arc::new(item),
                data: data.into(),
            });
        }
    }
    list
}

fn designs() -> &'static [Style] {
    static DESIGNS: OnceLock<Vec<Style>> = OnceLock::new();
    DESIGNS.get_or_init(|| {
        let mut all = Vec::new();
        for (name, palette) in PALETTES {
            for (slot, piece) in [
                (Slot::Head, "Diadem"),
                (Slot::Back, "Jetpack"),
                (Slot::Torso, "Tunic"),
                (Slot::Shoulder, "Owl"),
                (Slot::Companion, "Lantern"),
                (Slot::NameTag, "Star"),
                (Slot::Trail, "Sparks"),
                (Slot::Aura, "Orbit"),
            ] {
                let id = format!("local_{}_{}", name.to_ascii_lowercase(), slot_name(slot));
                if let Ok(item) = design(&id, format!("{name} {piece}"), slot, palette) {
                    all.push(item);
                }
            }
        }
        all
    })
}

fn design(id: &str, label: String, slot: Slot, palette: [u32; 4]) -> Result<Style, String> {
    let sprite = matches!(slot, Slot::NameTag | Slot::Trail);
    let side = if sprite { 8 } else { 64 };
    let texture = image::RgbaImage::from_fn(side, side, |x, y| {
        if sprite {
            let d = (2 * x).abs_diff(7) + (2 * y).abs_diff(7);
            if d <= 4 {
                color(palette[3])
            } else if (2 * x).abs_diff(7) == 1 || (2 * y).abs_diff(7) == 1 {
                color(palette[2])
            } else {
                image::Rgba([0; 4])
            }
        } else {
            let band = y / 16;
            let index = match band {
                0 => {
                    if (x + y) % 7 == 0 {
                        3
                    } else {
                        2
                    }
                }
                1 => {
                    if x % 4 == 0 {
                        0
                    } else {
                        1
                    }
                }
                2 => 3,
                _ => 0,
            };
            color(palette[index])
        }
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    texture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let png = base64::engine::general_purpose::STANDARD.encode(bytes.into_inner());
    let mut data =
        json!({"format":1,"id":id,"slot":slot_name(slot),"texture":{"png":png},"parts":[]});
    let cube = |x: i32, y: i32, z: i32, w: i32, h: i32, d: i32, band: i32| json!({"origin":[x,y,z], "size":[w,h,d], "uv":[0,band*16]});
    let mut cubes = Vec::new();
    match slot {
        Slot::Head => {
            data["bone"] = json!("head");
            cubes.extend([
                cube(-5, -9, -5, 10, 2, 1, 0),
                cube(-5, -9, 4, 10, 2, 1, 0),
                cube(-5, -9, -4, 1, 2, 8, 1),
                cube(4, -9, -4, 1, 2, 8, 1),
            ]);
            for x in [-5, -1, 3] {
                cubes.push(cube(x, -11, -5, 2, 2, 1, 2));
            }
        }
        Slot::Back => {
            data["bone"] = json!("body");
            cubes.push(cube(-3, 1, 2, 6, 8, 2, 1));
            for x in [-4, 1] {
                cubes.extend([
                    cube(x, 2, 4, 3, 6, 3, 0),
                    cube(x, 1, 4, 3, 1, 3, 2),
                    cube(x, 8, 4, 3, 2, 3, 3),
                    cube(x + 1, 10, 5, 1, 2, 1, 2),
                ]);
            }
        }
        Slot::Torso => {
            data["bone"] = json!("body");
            cubes.extend([
                cube(-5, 0, -3, 10, 11, 6, 1),
                cube(-5, 0, -4, 10, 2, 2, 0),
                cube(-5, 9, -4, 10, 2, 2, 0),
                cube(-1, 8, -5, 2, 3, 1, 2),
            ]);
        }
        Slot::Shoulder => {
            data["bone"] = json!("body");
            cubes.extend([
                cube(4, -4, -2, 4, 4, 4, 1),
                cube(4, -7, -2, 4, 3, 4, 0),
                cube(4, -6, -3, 1, 1, 1, 2),
                cube(7, -6, -3, 1, 1, 1, 2),
                cube(5, -5, -3, 2, 1, 1, 3),
            ]);
        }
        Slot::Companion => {
            data["companion"] = json!({"anchor":[-16,-4,8],"lag":7,"glow":true});
            data["animations"] =
                json!([{"part":"gem","motion":"bob","axis":"y","period":45,"amplitude":1}]);
            cubes.extend([
                cube(-2, -2, -2, 4, 4, 4, 0),
                cube(-2, -3, -2, 4, 1, 4, 1),
                cube(-2, 2, -2, 4, 1, 4, 1),
                cube(-1, 3, -1, 2, 2, 2, 2),
            ]);
        }
        Slot::NameTag => data["tag"] = json!({"line":format!("#{:06x}",palette[2])}),
        Slot::Trail => {
            data["trail"] = json!({"rate":1.5,"lifetime":18,"size":[1.5,2.5],"gravity":-0.01,"drift":0.5,"spin":6,"fade":true,"glow":true})
        }
        Slot::Aura => {
            data["aura"] = json!({"at":"feet","alpha":0.48,"glow":true});
            data["animations"] = json!([{"part":"gem","motion":"spin","axis":"y","period":75}]);
            for (x, z) in [
                (8, 0),
                (6, 6),
                (0, 8),
                (-6, 6),
                (-8, 0),
                (-6, -6),
                (0, -8),
                (6, -6),
            ] {
                cubes.push(cube(x - 1, -2, z - 1, 2, 1, 2, 0));
            }
        }
        Slot::Emote => return Err("An emote needs an animation track.".into()),
    }
    if !cubes.is_empty() {
        data["parts"] = json!([{"name":"gem","cubes":cubes}]);
    }
    let data = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
    let item = Item::parse(&data).map_err(|e| e.to_string())?;
    Ok(Style {
        label,
        item: Arc::new(item),
        data: data.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_local_design_can_be_worn_and_cleared_without_the_service() {
        let tmp = tempfile::tempdir().unwrap();
        let list = collection(tmp.path());
        assert_eq!(
            list.len(),
            48,
            "{:?}",
            list.iter().map(|s| s.label.as_str()).collect::<Vec<_>>()
        );
        for style in &list {
            equip(tmp.path(), slot_name(style.item.slot), Some(style)).unwrap();
            assert!(horizon_cosmetics::local::outfit(tmp.path())
                .iter()
                .any(|i| i.id == style.item.id));
        }
        assert_eq!(horizon_cosmetics::local::outfit(tmp.path()).len(), 8);
        equip(tmp.path(), "head", None).unwrap();
        assert_eq!(horizon_cosmetics::local::outfit(tmp.path()).len(), 7);
        assert!(equip(tmp.path(), "../", Some(&list[0])).is_err());
    }
}
