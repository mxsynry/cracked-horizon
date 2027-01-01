use super::{error, NewServer, Profile, Software, JAR};
use crate::browser::{download, FileRef};
use crate::i18n::{tr, trf};
use crate::{backend, downloads, java, loaders, minecraft_versions, sources};
use horizon_addresses::{
    FABRIC_META, MOJANG_SERVER_DOWNLOADS, OFFLINE_README, PAPER_DOWNLOADS, PAPER_DOWNLOAD_API,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(super) enum Download {
    Vanilla {
        url: String,
        size: u64,
        sha1: String,
    },
    Paper {
        url: String,
        size: u64,
        sha256: String,
    },
    Fabric {
        url: String,
    },
    Local,
}

fn json(url: &str) -> Result<Value, String> {
    let agent = crate::proxy::agent(
        ureq::AgentBuilder::new()
            .https_only(true)
            .timeout(Duration::from_secs(20))
            .user_agent(&format!(
                "HorizonOffline/{} ({OFFLINE_README})",
                backend::VERSION
            )),
        url,
    )
    .build();
    let bytes = agent.get(url).call().map_err(error)?;
    serde_json::from_reader(bytes.into_reader().take(16 << 20)).map_err(error)
}

pub(super) fn version(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.len() <= 80
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
}

fn checked_url(url: &str, base: &str) -> bool {
    if !url.starts_with(base) {
        return false;
    }
    reqwest::Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
    })
}

fn mojang_url(url: &str) -> bool {
    MOJANG_SERVER_DOWNLOADS
        .iter()
        .any(|base| checked_url(url, base))
}

fn hash(value: &Value, length: usize) -> Option<String> {
    value
        .as_str()
        .filter(|text| text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
}

fn paper_build(builds: &Value) -> Result<Option<(String, Download)>, String> {
    let Some((number, jar)) = builds
        .as_array()
        .ok_or_else(|| tr("Paper returned an unreadable build list.").to_string())?
        .iter()
        .filter(|build| build["channel"] == "STABLE")
        .filter_map(|build| Some((build["id"].as_u64()?, &build["downloads"]["server:default"])))
        .filter(|(_, jar)| jar.is_object())
        .max_by_key(|(number, _)| *number)
    else {
        return Ok(None);
    };
    let url = jar["url"]
        .as_str()
        .filter(|url| checked_url(url, PAPER_DOWNLOADS));
    let sum = hash(&jar["checksums"]["sha256"], 64);
    match (url, sum, jar["size"].as_u64()) {
        (Some(url), Some(sha256), Some(size)) if size > 0 => Ok(Some((
            number.to_string(),
            Download::Paper {
                url: url.into(),
                size,
                sha256,
            },
        ))),
        _ => Err(tr("Paper did not provide a verified server download.").into()),
    }
}

fn paper_for<'a>(
    requested: &str,
    versions: &'a minecraft_versions::Versions,
) -> Result<(&'a minecraft_versions::Version, String, Download), String> {
    let list_builds = |minecraft: &str| {
        if !version(minecraft) {
            return Err(tr("Choose a valid Minecraft server version.").into());
        }
        paper_build(&json(&format!(
            "{PAPER_DOWNLOAD_API}/versions/{minecraft}/builds"
        ))?)
    };
    if !matches!(requested.trim(), "latest" | "release") {
        let chosen = versions.find(requested)?;
        let (build, download) = list_builds(&chosen.id)?.ok_or_else(|| {
            trf(
                "Paper has no stable build for Minecraft {version}.",
                &[("version", &chosen.id)],
            )
        })?;
        return Ok((chosen, build, download));
    }
    let catalog = json(PAPER_DOWNLOAD_API)?;
    let grouped = catalog["versions"]
        .as_object()
        .ok_or_else(|| tr("Paper returned an unreadable build list.").to_string())?;
    let listed: std::collections::HashSet<&str> = grouped
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    for release in versions
        .of(false, false)
        .filter(|release| listed.contains(release.id.as_str()))
    {
        if let Some((build, download)) = list_builds(&release.id)? {
            return Ok((release, build, download));
        }
    }
    Err(tr("Paper has no stable server release.").into())
}

fn fabric_build(minecraft: &str) -> Result<(String, Download), String> {
    let loader = loaders::choose("fabric", minecraft, None)?;
    let installers = json(&format!("{FABRIC_META}/versions/installer"))?;
    let installer = installers
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| item["stable"] == true)
        .and_then(|item| item["version"].as_str())
        .filter(|id| version(id))
        .ok_or_else(|| tr("Fabric has no stable server installer.").to_string())?;
    if !version(&loader.version) {
        return Err(tr("Fabric returned an invalid loader version.").into());
    }
    let build = loader.version;
    let url = format!("{FABRIC_META}/versions/loader/{minecraft}/{build}/{installer}/server/jar");
    Ok((build, Download::Fabric { url }))
}

pub(super) fn resolve(name: &str, spec: &NewServer) -> Result<Profile, String> {
    let list = minecraft_versions::load()?;
    let (minecraft, paper) = if spec.software == Software::Paper {
        let (version, build, download) = paper_for(&spec.minecraft, &list)?;
        (version, Some((build, download)))
    } else {
        (list.find(&spec.minecraft)?, None)
    };
    if !version(&minecraft.id) {
        return Err(tr("Choose a valid Minecraft server version.").into());
    }
    let metadata = sources::fetch_checked(&downloads::get_bytes, &minecraft.url, &minecraft.sha1)?;
    let document: Value = serde_json::from_slice(&metadata).map_err(error)?;
    let need = java::Need::of(&document);
    let (build, download) = match spec.software {
        Software::Vanilla => {
            let missing = || {
                trf(
                    "Mojang offers no server JAR for Minecraft {version}.",
                    &[("version", &minecraft.id)],
                )
            };
            let jar = &document["downloads"]["server"];
            let url = jar["url"]
                .as_str()
                .filter(|url| mojang_url(url))
                .ok_or_else(missing)?;
            let sha1 = hash(&jar["sha1"], 40).ok_or_else(missing)?;
            let size = jar["size"]
                .as_u64()
                .filter(|size| *size > 0)
                .ok_or_else(missing)?;
            (
                String::new(),
                Download::Vanilla {
                    url: url.into(),
                    size,
                    sha1,
                },
            )
        }
        Software::Fabric => fabric_build(&minecraft.id)?,
        Software::Paper => {
            paper.expect("Paper resolves the build together with the Minecraft version")
        }
        Software::Local => (String::new(), Download::Local),
    };
    Ok(Profile {
        name: name.to_owned(),
        minecraft: minecraft.id.clone(),
        software: spec.software,
        build,
        java_major: need.major,
        java_component: need.component,
        settings: spec.settings,
        download,
    })
}

pub(super) fn check_jar(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(error)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|_| tr("Choose a runnable Java server JAR.").to_string())?;
    let mut manifest = String::new();
    archive
        .by_name("META-INF/MANIFEST.MF")
        .map_err(error)?
        .take(64 << 10)
        .read_to_string(&mut manifest)
        .map_err(error)?;
    if !manifest.lines().any(|line| {
        line.strip_prefix("Main-Class:")
            .is_some_and(|value| !value.trim().is_empty())
    }) {
        return Err(tr("Choose a runnable Java server JAR.").into());
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).ok()?;
    Some(format!("{:x}", hash.finalize()))
}

fn pinned_jar(
    dir: &Path,
    file: FileRef,
    allowed: &dyn Fn(&str) -> bool,
    progress: &dyn Fn(f32),
) -> Result<PathBuf, String> {
    let mut folder = tempfile::Builder::new();
    let stage = folder.prefix(".java-jar-").tempdir_in(dir).map_err(error)?;
    let jar = download::fetch_from(&file, stage.path(), allowed, progress)?;
    check_jar(&jar)?;
    let path = dir.join(JAR);
    fs_replace(&jar, &path)?;
    Ok(path)
}

fn fs_replace(source: &Path, target: &Path) -> Result<(), String> {
    std::fs::rename(source, target).map_err(error)
}

impl Download {
    pub(super) fn software(&self) -> Software {
        match self {
            Self::Vanilla { .. } => Software::Vanilla,
            Self::Paper { .. } => Software::Paper,
            Self::Fabric { .. } => Software::Fabric,
            Self::Local => Software::Local,
        }
    }

    pub(super) fn install(&self, dir: &Path, progress: &dyn Fn(f32)) -> Result<PathBuf, String> {
        let path = dir.join(JAR);
        if path.is_symlink() {
            return Err(tr("Choose an unlinked Java server JAR.").into());
        }
        let file = |url: &str, size, sha1, sha256| FileRef {
            url: url.into(),
            name: JAR.into(),
            size,
            sha1,
            sha256,
            sha512: None,
            primary: true,
        };
        match self {
            Self::Vanilla { url, size, sha1 } => {
                if sources::sha1_file(&path).as_deref() == Some(sha1) {
                    return Ok(path);
                }
                pinned_jar(
                    dir,
                    file(url, *size, Some(sha1.clone()), None),
                    &mojang_url,
                    progress,
                )
            }
            Self::Paper { url, size, sha256 } => {
                if sha256_file(&path).as_deref() == Some(sha256) {
                    return Ok(path);
                }
                pinned_jar(
                    dir,
                    file(url, *size, None, Some(sha256.clone())),
                    &|url| checked_url(url, PAPER_DOWNLOADS),
                    progress,
                )
            }
            Self::Fabric { url } => {
                if check_jar(&path).is_ok() {
                    return Ok(path);
                }
                let base = format!("{FABRIC_META}/versions/loader/");
                if !checked_url(url, &base) || !url.ends_with("/server/jar") {
                    return Err(tr("Fabric returned an invalid server download.").into());
                }
                let response = backend::agent(url).get(url).call().map_err(error)?;
                let mut jar = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
                let bytes = std::io::copy(
                    &mut response.into_reader().take(32 << 20),
                    jar.as_file_mut(),
                )
                .map_err(error)?;
                if bytes == 32 << 20 {
                    return Err(tr("The Fabric bootstrap download is too large.").into());
                }
                check_jar(jar.path())?;
                jar.as_file().sync_all().map_err(error)?;
                jar.persist(&path).map_err(error)?;
                Ok(path)
            }
            Self::Local => {
                check_jar(&path)?;
                Ok(path)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn paper_pins_the_latest_stable_build_and_its_checksum() {
        let artifact = json!({
            "url": format!("{PAPER_DOWNLOADS}paper.jar"),
            "size": 1800,
            "checksums": {"sha256": "1".repeat(64)}
        });
        let reply = json!([
            {"id": 20, "channel": "STABLE", "downloads": {"server:default": artifact}},
            {"id": 50, "channel": "EXPERIMENTAL", "downloads": {"server:default": artifact}},
            {"id": 22, "channel": "STABLE", "downloads": {"server:default": artifact}}
        ]);
        let (build, file) = paper_build(&reply).unwrap().unwrap();
        assert_eq!(build, "22");
        assert!(
            matches!(file, Download::Paper { size: 1800, sha256, .. } if sha256 == "1".repeat(64))
        );
        let mut invalid = reply;
        invalid[2]["downloads"]["server:default"]["url"] =
            json!("https://fill-data.papermc.io.example.org/paper.jar");
        assert!(paper_build(&invalid).is_err());
    }
}
