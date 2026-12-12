//! Player supplied cosmetics, kept on the machine and applied to the local model.
use crate::{Item, Slot, Worn};
use std::{collections::HashSet, fs, io::Read, path::Path, sync::Arc};

pub const OUTFIT_ENV: &str = "HORIZON_COSMETICS_OUTFIT";

pub fn read(path: &Path) -> Result<(Item, Vec<u8>), String> {
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("The cosmetic file exceeds 1 MiB.".into());
    }
    let item = Item::parse(&bytes).map_err(|error| error.to_string())?;
    Ok((item, bytes))
}

/// Reads every valid item in the outfit, with one item per wearable slot.
pub fn outfit(dir: &Path) -> Worn {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort_unstable();
    let mut slots = HashSet::new();
    let mut emotes = HashSet::new();
    files
        .iter()
        .filter_map(|file| read(file).ok().map(|(item, _)| item))
        .filter(|item| match item.slot {
            Slot::Emote => emotes.insert(item.id.clone()),
            slot => slots.insert(slot),
        })
        .map(Arc::new)
        .collect()
}
