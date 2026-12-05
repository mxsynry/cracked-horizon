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
    assert_eq!(overrides(&path, &stage).unwrap(), 2);
    assert_eq!(fs::read(stage.join("config/game.toml")).unwrap(), b"client");
    assert_eq!(
        fs::read(stage.join("shaderpacks/sky.zip")).unwrap(),
        b"shader"
    );
    assert!(!stage.join("server.properties").exists());
    let bad = root.path().join("bad.mrpack");
    archive(&bad, &[("overrides/../outside", b"escape")]);
    assert!(overrides(&bad, &stage).is_err());
    assert!(!root.path().join("outside").exists());
}
