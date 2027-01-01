//! CurseForge's API uses a key from the environment or the local keychain.
//! Downloads are checked against the provider's SHA-1.
use super::{modrinth::encode, FileRef, Kind, Project, Query, Source, SourceId, Version, GAME};
use horizon_addresses::CURSEFORGE_API as API;
use serde_json::Value;
use std::sync::{Mutex, OnceLock};

const SAVED_KEY: &str = "curseforge-api-key";

/// The download page for a file the author distributes on CurseForge only.
pub fn manual_file_page(project: &Project, version: &Version) -> Option<String> {
    if project.source != SourceId::CurseForge
        || version.blocked.is_none()
        || version.file().is_some()
        || version.id.parse::<u64>().ok().is_none()
    {
        return None;
    }
    let mut url = reqwest::Url::parse(&project.page).ok()?;
    if url.scheme() != "https"
        || !url
            .host_str()
            .is_some_and(|host| horizon_addresses::CURSEFORGE_WEB_HOSTS.contains(&host))
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push("files")
        .push(&version.id);
    Some(url.into())
}

fn saved_key() -> &'static Mutex<Option<String>> {
    static KEY: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    KEY.get_or_init(|| Mutex::new(crate::account::keychain().get(SAVED_KEY).ok().flatten()))
}

pub fn save_key(value: &str) -> Result<bool, String> {
    let value = value.trim();
    if value.len() > 256 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Enter a CurseForge API key without spaces.".into());
    }
    let store = crate::account::keychain();
    let mut saved = saved_key()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if value.is_empty() {
        store.delete(SAVED_KEY)?;
        *saved = None;
    } else {
        store.set(SAVED_KEY, value)?;
        *saved = Some(value.into());
    }
    Ok(store.persistent())
}
/// Minecraft's game id on CurseForge.
const MINECRAFT: u64 = 432;
/// `HashAlgo` in CurseForge's schema.
const SHA1: u64 = 1;
/// `FileRelationType::RequiredDependency`.
const REQUIRED: u64 = 3;

pub struct CurseForge {
    key: String,
}

/// CurseForge's class id for a kind.
fn class(kind: Kind) -> u64 {
    match kind {
        Kind::ResourcePack => 12,
        Kind::Modpack => 4471,
        Kind::Mod => 6,
        Kind::Shader => 6552,
        Kind::DataPack => 6945,
    }
}

/// The kind of a CurseForge class.
fn kind_of(class_id: u64) -> Option<Kind> {
    Kind::ALL.into_iter().find(|k| class(*k) == class_id)
}

/// The key: the environment's, else the saved key. Empty counts as none.
pub(super) fn key(
    runtime: Option<String>,
    saved: impl FnOnce() -> Option<String>,
) -> Option<String> {
    runtime
        .filter(|value| !value.trim().is_empty())
        .or_else(saved)
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
}

impl CurseForge {
    /// The source, when the environment or the keychain provides a key.
    pub fn from_env() -> Option<Self> {
        key(std::env::var("HORIZON_CURSEFORGE_API_KEY").ok(), || {
            saved_key()
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        })
        .map(|key| Self { key })
    }

    fn get(&self, url: &str) -> Result<Value, String> {
        let response = super::download::credentialed_agent(url)
            .get(url)
            .set("x-api-key", &self.key)
            .set("Accept", "application/json")
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(401 | 403, _) => {
                    "CurseForge refused the launcher's API key.".into()
                }
                ureq::Error::Status(code, _) => format!("CurseForge answered {code}."),
                ureq::Error::Transport(t) => format!("No connection to CurseForge: {t}"),
            })?;
        if response.status() != 200 {
            return Err(format!("CurseForge answered {}.", response.status()));
        }
        response
            .into_json()
            .map_err(|e| format!("CurseForge's answer wasn't readable: {e}"))
    }

    /// Resolve a pack's pinned file through CurseForge's authorized download metadata.
    pub fn pack_file(&self, project: u64, id: u64) -> Result<(Kind, FileRef), String> {
        use crate::i18n::trf;
        let project_info = self.project(&project.to_string())?;
        let found = self.get(&format!("{API}/mods/{project}/files/{id}"))?;
        let data = &found["data"];
        let version = parse_file(data)
            .filter(|_| data["modId"].as_u64() == Some(project) && data["id"].as_u64() == Some(id))
            .filter(|_| data["isAvailable"].as_bool() != Some(false))
            .ok_or_else(|| {
                trf(
                    "CurseForge file {file} for {project} is unavailable.",
                    &[("file", &id.to_string()), ("project", &project_info.title)],
                )
            })?;
        let file = version.file().cloned().ok_or_else(|| {
            trf(
                "CurseForge only offers {project} file {file} on its website.",
                &[("file", &id.to_string()), ("project", &project_info.title)],
            )
        })?;
        Ok((project_info.kind, file))
    }

    fn files(&self, project: &Project, minecraft: Option<&str>) -> Result<Vec<Version>, String> {
        let mut url = format!("{API}/mods/{}/files?pageSize=50", encode(&project.id));
        if let Some(game) = minecraft {
            url.push_str(&format!("&gameVersion={}", encode(game)));
        }
        let mut all = Vec::new();
        for index in (0..500).step_by(50) {
            let page = self.get(&format!("{url}&index={index}"))?;
            let data = page["data"]
                .as_array()
                .ok_or("CurseForge returned no file list.")?;
            all.extend(
                data.iter()
                    .filter(|file| file["isAvailable"].as_bool() != Some(false))
                    .filter_map(parse_file)
                    .map(|mut version| {
                        if matches!(
                            project.kind,
                            Kind::ResourcePack | Kind::Shader | Kind::DataPack
                        ) {
                            version.loaders.push("minecraft".into());
                        }
                        version
                    }),
            );
            let total = page["pagination"]["totalCount"]
                .as_u64()
                .unwrap_or_default();
            if data.is_empty() || (index + data.len()) as u64 >= total {
                break;
            }
        }
        all.sort_by(|a, b| b.published.cmp(&a.published));
        Ok(all)
    }
}

pub(super) fn search_url(query: &Query) -> String {
    let mut url = format!(
        "{API}/mods/search?gameId={MINECRAFT}&classId={}&sortField={}&sortOrder=desc&index={}&pageSize={}",
        class(query.kind),
        query.filters.sort(&query.text).curseforge(),
        query.offset,
        query.limit.clamp(1, 50),
    );
    if let Some(v) = &query.filters.game_version {
        url.push_str(&format!("&gameVersion={}", encode(v)));
    } else if !query.everything && matches!(query.kind, Kind::ResourcePack | Kind::Mod) {
        url.push_str(&format!("&gameVersion={GAME}"));
    }
    if !query.text.is_empty() {
        url.push_str("&searchFilter=");
        url.push_str(&encode(&query.text));
    }
    let loader = match query.filters.loader.as_deref() {
        Some("forge") => Some(1),
        Some("fabric") => Some(4),
        // Quilt instances can also install compatible Fabric files.
        Some("neoforge") => Some(6),
        _ => None,
    };
    if let Some(loader) = loader {
        url.push_str(&format!("&modLoaderType={loader}"));
    }
    url
}

/// CurseForge mixes Minecraft versions and loader names (`Fabric`, `NeoForge`) in one
/// list: digits first is a version, the rest are loaders, in lowercase as Modrinth names them.
fn split_versions(list: &Value) -> (Vec<String>, Vec<String>) {
    let mut versions = Vec::new();
    let mut loaders = Vec::new();
    for v in list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if v.starts_with(|c: char| c.is_ascii_digit()) {
            versions.push(v.to_owned());
        } else {
            loaders.push(v.to_ascii_lowercase());
        }
    }
    versions.sort();
    versions.dedup();
    loaders.sort();
    loaders.dedup();
    (versions, loaders)
}

pub(super) fn parse_mod(m: &Value) -> Option<Project> {
    let kind = kind_of(m["classId"].as_u64()?)?;
    let latest = Value::Array(
        m["latestFilesIndexes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["gameVersion"].as_str())
            .map(|v| Value::String(v.to_owned()))
            .collect(),
    );
    let (game_versions, loaders) = split_versions(&latest);
    Some(Project {
        source: SourceId::CurseForge,
        id: m["id"].as_u64()?.to_string(),
        slug: m["slug"].as_str().unwrap_or_default().to_owned(),
        title: m["name"].as_str().unwrap_or_default().to_owned(),
        summary: m["summary"].as_str().unwrap_or_default().to_owned(),
        author: m["authors"][0]["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        downloads: m["downloadCount"].as_f64().unwrap_or(0.) as u64,
        // The page is opened by the OS: only an https link is kept.
        page: m["links"]["websiteUrl"]
            .as_str()
            .and_then(super::details::https)
            .unwrap_or_default(),
        icon: m["logo"]["thumbnailUrl"].as_str().map(str::to_owned),
        // CurseForge's API doesn't say; the project page does.
        license: String::new(),
        kind,
        game_versions,
        loaders,
        blocked: None,
    })
}

pub(super) fn parse_file(f: &Value) -> Option<Version> {
    let (game_versions, loaders) = split_versions(&f["gameVersions"]);
    let name = f["fileName"].as_str()?.to_owned();
    let sha1 = f["hashes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|h| h["algo"].as_u64() == Some(SHA1))
        .and_then(|h| h["value"].as_str())
        .map(str::to_ascii_lowercase);
    let url = f["downloadUrl"].as_str().filter(|u| !u.is_empty());
    let files = url
        .map(|url| {
            vec![FileRef {
                url: url.to_owned(),
                name: name.clone(),
                size: f["fileLength"].as_u64().unwrap_or(0),
                sha512: None,
                sha256: None,
                sha1,
                primary: true,
            }]
        })
        .unwrap_or_default();
    Some(Version {
        id: f["id"].as_u64()?.to_string(),
        number: f["displayName"].as_str().unwrap_or(&name).to_owned(),
        published: f["fileDate"].as_str().unwrap_or_default().to_owned(),
        game_versions,
        loaders,
        files,
        optional: Vec::new(),
        required: f["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["relationType"].as_u64() == Some(REQUIRED))
            .filter_map(|d| d["modId"].as_u64().map(|id| id.to_string()))
            .collect(),
        blocked: url
            .is_none()
            .then(|| "Its author allows downloads from CurseForge's own site only.".to_owned()),
    })
}

impl Source for CurseForge {
    fn id(&self) -> SourceId {
        SourceId::CurseForge
    }

    fn search(&self, query: &Query) -> Result<Vec<Project>, String> {
        let found = self.get(&search_url(query))?;
        Ok(found["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(parse_mod)
            .collect())
    }

    fn project(&self, id: &str) -> Result<Project, String> {
        let m = self.get(&format!("{API}/mods/{}", encode(id)))?;
        parse_mod(&m["data"])
            .ok_or_else(|| format!("CurseForge: {id} is not a pack Horizon loads."))
    }

    fn versions(&self, project: &Project) -> Result<Vec<Version>, String> {
        self.files(project, None)
    }

    fn versions_for(&self, project: &Project, minecraft: &str) -> Result<Vec<Version>, String> {
        self.files(project, Some(minecraft))
    }
}
