// SPDX-License-Identifier: GPL-3.0-or-later
//! Test the export against FolaMC's own reader types. These definitions are compiled
//! only in this standalone test. Adapted from Fola-Org/FolaMC at c86796298171e3b091a3bc66a7b300ce37e32ab6,
//! src/lib/launcher-core/src/java/{instances,modpack}.rs. See LICENSES/GPL-3.0.txt.
//! The original file I/O is replaced with bounded reads of locally generated fixtures.

use horizon_launcher::export::{export, Format};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::Read;

/// Persisted `instance.json` stored inside every instance folder.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstanceConfig {
    #[serde(default = "default_format")]
    pub format_version: u32,
    pub name: String,
    pub engine: String,
    pub loader: String,
    pub game_version: String,
    pub loader_version: String,
    #[serde(default)]
    pub icon_seed: u32,
    #[serde(default)]
    pub icon_bg: Option<String>,
    #[serde(default)]
    pub icon_symbol: Option<String>,
    #[serde(default)]
    pub icon_image: Option<String>,
    #[serde(default)]
    pub modpack_file: Option<String>,
    #[serde(default)]
    pub imported_from: Option<String>,
    #[serde(default)]
    pub created_at: String,
    /// True once the "Preparing …" flow (jar / index / loader parts)
    /// finished for this instance. Old instances and imports default to
    /// true — they were created before the flow existed.
    #[serde(default = "default_true")]
    pub prepared: bool,
    /// Forge / NeoForge: the installer processors are deferred to the
    /// engine's first launch (they need a running JVM).
    #[serde(default)]
    pub processors_pending: bool,
    /// The managed Java this instance runs on (a `java` executable path
    /// inside JavaManager); None = use the launcher's detected runtime.
    #[serde(default)]
    pub java_path: Option<String>,
}

fn default_format() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

/// One `files[]` row of an mrpack-style manifest.
#[derive(Clone, Debug)]
pub struct ModpackDownload {
    /// Destination path relative to the game dir ("mods/sodium.jar").
    pub path: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: u64,
}

/// A parsed `modrinth.index.json`.
#[derive(Clone, Debug, Default)]
pub struct ModpackManifest {
    pub name: String,
    pub version: String,
    pub game_version: String,
    pub loader: String,
    pub loader_version: String,
    pub downloads: Vec<ModpackDownload>,
}

/// Parse a modrinth.index.json into our manifest shape.
pub fn parse_manifest(value: &Value) -> ModpackManifest {
    let deps = value.get("dependencies").cloned().unwrap_or_default();
    let dep = |key: &str| {
        deps.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let (loader, loader_version) = if !dep("fabric-loader").is_empty() {
        ("Fabric".to_string(), dep("fabric-loader"))
    } else if !dep("quilt-loader").is_empty() {
        ("Quilt".to_string(), dep("quilt-loader"))
    } else if !dep("neoforge").is_empty() {
        ("NeoForge".to_string(), dep("neoforge"))
    } else if !dep("forge").is_empty() {
        ("Forge".to_string(), dep("forge"))
    } else {
        ("Vanilla".to_string(), String::new())
    };
    let mut downloads = Vec::new();
    if let Some(files) = value.get("files").and_then(|f| f.as_array()) {
        for file in files {
            let Some(path) = file.get("path").and_then(|p| p.as_str()) else {
                continue;
            };
            let url = file
                .get("downloads")
                .and_then(|d| d.as_array())
                .and_then(|list| list.first())
                .and_then(|u| u.as_str())
                .map(str::to_string)
                .filter(|u| !u.is_empty());
            downloads.push(ModpackDownload {
                path: path.to_string(),
                url,
                sha1: file
                    .pointer("/hashes/sha1")
                    .and_then(|h| h.as_str())
                    .map(str::to_string),
                size: file.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
            });
        }
    }
    ModpackManifest {
        name: str_field(value, "name"),
        version: str_field(value, "versionId"),
        game_version: dep("minecraft"),
        loader,
        loader_version,
        downloads,
    }
}

fn str_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

#[test]
fn fola_reads_the_marker_and_both_export_layouts() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("profile");
    fs::create_dir(&home).unwrap();
    fs::write(home.join("options.txt"), "fullscreen:true").unwrap();
    for format in [Format::Fmcpack, Format::Fmczip, Format::Hfmc, Format::Sfmc] {
        let path = temp.path().join(format!("play.{}", format.extension()));
        export(&home, "Test", format, &[], &[], &path).unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        let mut read = |key: &str| {
            let mut bytes = Vec::new();
            zip.by_name(key)
                .unwrap()
                .take(1024 * 1024)
                .read_to_end(&mut bytes)
                .unwrap();
            bytes
        };
        let cfg: InstanceConfig = serde_json::from_slice(&read("fola.instance.json")).unwrap();
        assert_eq!(cfg.name, "Test");
        assert!(!cfg.prepared && cfg.java_path.is_none());
        assert_eq!(
            cfg.engine,
            if format == Format::Sfmc {
                "sunrise"
            } else {
                "horizon"
            }
        );
        if format == Format::Fmcpack {
            let manifest =
                parse_manifest(&serde_json::from_slice(&read("modrinth.index.json")).unwrap());
            assert_eq!(manifest.name, cfg.name);
            assert_eq!(manifest.game_version, cfg.game_version);
            assert_eq!(read("overrides/options.txt"), b"fullscreen:true");
        } else {
            assert_eq!(read("minecraft/options.txt"), b"fullscreen:true");
        }
    }
}
