//! Runs HorizonX with its own server files and reads its local join addresses.
use crate::{backend, i18n::tr, process, servers::Entry};
use serde::Deserialize;
use std::{
    fs,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::{Path, PathBuf},
};

pub const SUPPORTED: bool = COMPANION
    || cfg!(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        any(target_os = "macos", windows)
    ));

pub const COMPANION: bool = cfg!(all(
    target_arch = "x86_64",
    any(target_os = "linux", windows)
));

fn home() -> PathBuf {
    backend::data_dir().join("horizonx")
}

pub fn launch(package: &Path) -> Result<(), String> {
    let root = fs::canonicalize(package)
        .map(backend::plain)
        .map_err(|error| error.to_string())?;
    let program = executable(&root)?;
    let data = std::path::absolute(home()).map_err(|error| error.to_string())?;
    fs::create_dir_all(&data).map_err(|error| error.to_string())?;
    process::command(&program)
        .current_dir(program.parent().unwrap_or(&root))
        .env("HORIZON_LAUNCHER_HOME", &data)
        .env(
            "HORIZON_LAUNCHER_LOCATION_FILE",
            data.join("data-location.json"),
        )
        .env("HORIZON_HOME", data.join("game"))
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn executable(root: &Path) -> Result<PathBuf, String> {
    if !COMPANION {
        return Err(tr("HorizonX publishes hosting builds for Windows and Linux x64.").into());
    }
    let suffix = std::env::consts::EXE_SUFFIX;
    let launcher = format!("HorizonX{suffix}");
    let engine = format!("engines/horizonsx/horizon-client{suffix}");
    [
        root.to_owned(),
        root.join("linux"),
        root.join("programs"),
        root.join("programs/linux"),
    ]
    .into_iter()
    .find(|dir| dir.join(&launcher).is_file() && dir.join(&engine).is_file())
    .map(|dir| dir.join(&launcher))
    .ok_or_else(|| tr("Choose the extracted HorizonX folder with its bundled engine.").into())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub local: SocketAddr,
    pub playit: Option<String>,
}

pub fn servers() -> Result<Vec<Server>, String> {
    servers_in(&home())
}

fn servers_in(home: &Path) -> Result<Vec<Server>, String> {
    let text = match fs::read_to_string(home.join("servers.json")) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let entries: Vec<Entry> = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    Ok(entries.into_iter().filter_map(local_server).collect())
}

fn local_server(entry: Entry) -> Option<Server> {
    if entry.host.is_some() || !entry.dir.is_absolute() {
        return None;
    }
    let text = fs::read_to_string(entry.dir.join("server.toml")).ok()?;
    let config: toml::Value = toml::from_str(&text).ok()?;
    let server = config.get("server")?;
    let port = match server.get("port") {
        Some(value) => u16::try_from(value.as_integer()?).ok()?,
        None => 25565,
    };
    if port == 0 {
        return None;
    }
    let ip = match server
        .get("bind")
        .and_then(toml::Value::as_str)
        .unwrap_or("")
    {
        "" | "0.0.0.0" | "localhost" => Ipv4Addr::LOCALHOST.into(),
        "::" | "[::]" => Ipv6Addr::LOCALHOST.into(),
        bind => bind.parse::<IpAddr>().ok()?,
    };
    Some(Server {
        name: entry.name,
        local: SocketAddr::new(ip, port),
        playit: playit_address(&entry.dir),
    })
}

fn playit_address(dir: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct Status {
        state: i32,
        address: Option<String>,
    }
    let status = fs::read(dir.join("plugins/playit-gg/status.json")).ok()?;
    let status: Status = serde_json::from_slice(&status).ok()?;
    status.address.filter(|address| {
        status.state == 12
            && !address.is_empty()
            && address.len() <= 255
            && address
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(all(target_arch = "x86_64", any(target_os = "linux", windows)))]
    fn choosing_a_release_requires_the_companion_engine() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("programs");
        let dir = if cfg!(windows) {
            dir
        } else {
            dir.join("linux")
        };
        let suffix = std::env::consts::EXE_SUFFIX;
        let engine = dir.join("engines/horizonsx");
        fs::create_dir_all(&engine).unwrap();
        let launcher = dir.join(format!("HorizonX{suffix}"));
        fs::write(&launcher, []).unwrap();
        assert!(executable(folder.path()).is_err());
        fs::write(engine.join(format!("horizon-client{suffix}")), []).unwrap();
        assert_eq!(executable(folder.path()).unwrap(), launcher);
    }

    #[test]
    fn servers_use_local_ports_and_the_public_playit_address() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("world-host");
        let plugin = dir.join("plugins/playit-gg");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(
            dir.join("server.toml"),
            "[server]\nport = 25570\nbind = '0.0.0.0'\n",
        )
        .unwrap();
        fs::write(
            plugin.join("status.json"),
            r#"{"state":12,"address":"world.example.test:30001","claim_url":"https://example.test/private"}"#,
        ).unwrap();
        let entries = [
            Entry {
                name: "Workshop".into(),
                dir: dir.clone(),
                host: None,
            },
            Entry {
                name: "Remote".into(),
                dir,
                host: Some("remote-host".into()),
            },
        ];
        fs::write(
            home.path().join("servers.json"),
            serde_json::to_vec(&entries).unwrap(),
        )
        .unwrap();
        assert_eq!(
            servers_in(home.path()).unwrap(),
            vec![Server {
                name: "Workshop".into(),
                local: "127.0.0.1:25570".parse().unwrap(),
                playit: Some("world.example.test:30001".into()),
            }]
        );
    }
}
