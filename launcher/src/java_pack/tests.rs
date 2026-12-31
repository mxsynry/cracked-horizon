use super::*;
use std::io::Write;

fn archive(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn modpack_paths_and_sources_stay_in_the_new_instance() {
    for path in [
        "../outside",
        "/outside",
        "mods/../../outside",
        "mods\\bad.jar",
        "C:/bad.jar",
    ] {
        assert!(safe_path(path).is_err(), "{path}");
    }
    assert_eq!(
        safe_path("shaderpacks/good.zip").unwrap(),
        Path::new("shaderpacks/good.zip")
    );
    assert!(allowed("https://cdn.modrinth.com/data/example/file.jar"));
    assert!(!allowed("https://cdn.modrinth.com.evil.example/file.jar"));
    assert!(!allowed("http://cdn.modrinth.com/file.jar"));
}

#[test]
fn java_pack_copies_client_overrides_but_not_server_overrides() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example.mrpack");
    let stage = root.path().join("stage");
    archive(
        &path,
        &[
            ("overrides/config/game.toml", b"client"),
            ("client-overrides/shaderpacks/sky.zip", b"shader"),
            ("server-overrides/server.properties", b"server"),
        ],
    );
    let prefixes = &["overrides/", "client-overrides/"];
    assert_eq!(overrides(&path, &stage, prefixes).unwrap(), 2);
    assert_eq!(fs::read(stage.join("config/game.toml")).unwrap(), b"client");
    assert_eq!(
        fs::read(stage.join("shaderpacks/sky.zip")).unwrap(),
        b"shader"
    );
    assert!(!stage.join("server.properties").exists());
    let bad = root.path().join("bad.mrpack");
    archive(&bad, &[("overrides/../outside", b"escape")]);
    assert!(overrides(&bad, &stage, prefixes).is_err());
    assert!(!root.path().join("outside").exists());
}

#[test]
fn curseforge_uses_pinned_required_ids_and_the_manifest_override_folder() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("pack.zip");
    let manifest = br#"{
      "manifestType": "minecraftModpack",
      "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.4.0", "primary": true}]},
      "overrides": "client-files",
      "files": [{"projectID": 100, "fileID": 200, "required": true},
                {"projectID": 101, "fileID": 201, "required": false}]
    }"#;
    archive(
        &file,
        &[
            ("manifest.json", manifest),
            ("client-files/options.txt", b"selected"),
            ("overrides/options.txt", b"other"),
        ],
    );
    let manifest = curseforge_manifest(&file).unwrap().unwrap();
    let pack = import::curseforge(&manifest, &[]);
    assert_eq!(
        (
            pack.minecraft.as_str(),
            pack.loader.as_str(),
            pack.loader_version.as_str()
        ),
        ("1.20.1", "forge", "47.4.0")
    );
    assert_eq!(curseforge_required(&manifest).unwrap(), [(100, 200)]);
    let stage = root.path().join("stage");
    assert_eq!(overrides(&file, &stage, &["client-files/"]).unwrap(), 1);
    assert_eq!(fs::read(stage.join("options.txt")).unwrap(), b"selected");
}
