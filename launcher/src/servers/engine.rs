use super::{complete, point, runtime_root, set_config, Problem};
use crate::i18n::{tr, trf};
use horizon_server_launch::{config::Config, GAME_VERSION};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const BUNDLE: &str = "engines/horizonsx";
const ENGINE: &str = if cfg!(windows) {
    "horizon-client.exe"
} else {
    "horizon-client"
};

#[derive(Deserialize)]
struct Package<'a> {
    release: &'a str,
    revision: &'a str,
    minecraft: &'a str,
    #[serde(borrow)]
    platforms: BTreeMap<&'a str, Vec<File<'a>>>,
}

#[derive(Deserialize)]
struct File<'a> {
    path: &'a str,
    sha256: &'a str,
}

impl File<'_> {
    fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }
}

fn package() -> Result<Package<'static>, Problem> {
    serde_json::from_str(include_str!("../../../packaging/horizonx/engine.json"))
        .map_err(|error| Problem::plain(error.to_string()))
}

fn files<'a>(package: &'a Package<'static>) -> Option<&'a [File<'static>]> {
    if !crate::horizonx::SUPPORTED || package.minecraft != GAME_VERSION {
        return None;
    }
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("windows", "x86_64") => "windows-x64",
        ("linux", "x86_64") => "linux-x64",
        _ => return None,
    };
    package.platforms.get(platform).map(Vec::as_slice)
}

fn bundled() -> Option<PathBuf> {
    let path = crate::backend::packaged_files()?.join(BUNDLE);
    path.join(ENGINE).is_file().then_some(path)
}

pub fn available() -> bool {
    if !crate::horizonx::SUPPORTED {
        return false;
    }
    let Ok(package) = package() else { return false };
    files(&package).is_some()
        && (bundled().is_some()
            || runtime_root()
                .join(BUNDLE)
                .join(package.revision)
                .join(ENGINE)
                .is_file())
}

pub fn release() -> Option<&'static str> {
    package().ok().map(|package| package.release)
}

pub fn managed(path: &str) -> bool {
    let Ok(root) = std::path::absolute(runtime_root()) else {
        return false;
    };
    let path = Path::new(path);
    path.file_name() == Some(std::ffi::OsStr::new(ENGINE))
        && path.parent().and_then(Path::parent) == Some(root.join(BUNDLE).as_path())
}

/// Verify and install only the pinned engine from an extracted HorizonX release. Do not
/// start the companion application or change a server's explicitly configured executable.
pub fn import(root: &Path) -> Result<(), Problem> {
    let package = package()?;
    let files = files(&package)
        .ok_or_else(|| Problem::plain(tr("No HorizonX engine is published for this platform.")))?;
    let bundle = ["", "linux", "programs", "programs/linux"]
        .into_iter()
        .map(|base| root.join(base).join(BUNDLE))
        .chain(std::iter::once(root.to_owned()))
        .find(|dir| files.iter().all(|file| dir.join(file.name()).is_file()))
        .ok_or_else(|| {
            Problem::plain(tr(
                "Choose an extracted HorizonX release with its engine files.",
            ))
        })?;
    let runtime = std::path::absolute(runtime_root()).map_err(|e| Problem::plain(e.to_string()))?;
    install(&runtime, &bundle, package.revision, files).map_err(Problem::plain)?;
    Ok(())
}

/// Configure before both supervised and direct starts. Keep custom engines intact.
pub fn configure_default(dir: &Path) -> Result<(), Problem> {
    if !crate::horizonx::SUPPORTED {
        return Ok(());
    }
    let package = package()?;
    let Some(files) = files(&package) else {
        return Ok(());
    };
    let runtime = std::path::absolute(runtime_root()).map_err(|e| Problem::plain(e.to_string()))?;
    let managed = runtime.join(BUNDLE);
    let selected = managed.join(package.revision).join(ENGINE);
    let bundle = bundled();
    if !selected.is_file() && bundle.is_none() {
        return Ok(());
    }
    let config = Config::load(dir).map_err(Problem::plain)?;
    if !should_select(&config.engine.path, &managed, &selected) {
        return Ok(());
    }
    let installed = if let Some(bundle) = bundle {
        install(&runtime, &bundle, package.revision, files).map_err(|error| {
            Problem::plain(trf(
                "Couldn't install the HorizonX server engine. {error}",
                &[("error", &error)],
            ))
        })?
    } else {
        selected
    };
    let path = installed
        .to_str()
        .ok_or_else(|| Problem::plain(tr("The HorizonX engine path must be valid UTF-8.")))?;
    set_config(dir, &[("engine.path", path.to_owned())])?;
    Ok(())
}

fn should_select(configured: &str, managed: &Path, selected: &Path) -> bool {
    let configured_path = Path::new(configured);
    if configured_path == selected {
        return !selected.is_file();
    }
    configured.is_empty()
        || configured_path.parent().is_some_and(|parent| {
            parent.parent() == Some(managed) && configured_path.file_name() == selected.file_name()
        })
}

fn install(
    runtime: &Path,
    bundle: &Path,
    revision: &str,
    files: &[File<'_>],
) -> Result<PathBuf, String> {
    let parent = runtime.join(BUNDLE);
    let dest = parent.join(revision);
    let program = dest.join(ENGINE);
    if program.is_file() {
        return Ok(program);
    }
    let prepare = || -> io::Result<tempfile::TempDir> {
        fs::create_dir_all(&parent)?;
        let staging = tempfile::tempdir_in(&parent)?;
        for file in files {
            let target = staging.path().join(file.name());
            fs::copy(bundle.join(file.name()), &target)?;
            let mut input = fs::File::open(&target)?;
            let mut hash = Sha256::new();
            let mut buf = [0; 64 * 1024];
            loop {
                let n = input.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
            if format!("{:x}", hash.finalize()) != file.sha256 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    file.name().to_owned(),
                ));
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                staging.path().join(ENGINE),
                fs::Permissions::from_mode(0o755),
            )?;
        }
        // The supervisor finds the same prepared files when it starts the engine as a service.
        let local = staging.path().join(".local");
        let shared = runtime.join("game-files/horizon-client");
        fs::create_dir_all(&local)?;
        fs::create_dir_all(&shared)?;
        point(&local.join("horizon-client"), &shared)?;
        Ok(staging)
    };
    let staging = prepare().map_err(|error| error.to_string())?;
    complete(staging.path())?;
    match fs::rename(staging.path(), &dest) {
        Ok(()) => Ok(program),
        Err(_) if program.is_file() => Ok(program),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_import_does_not_publish_an_engine() {
        let root = tempfile::tempdir().unwrap();
        let runtime = root.path().join("runtime");
        fs::write(root.path().join(ENGINE), b"wrong engine").unwrap();
        assert!(install(
            &runtime,
            root.path(),
            "abc",
            &[File {
                path: ENGINE,
                sha256: "bad"
            }]
        )
        .is_err());
        assert!(!runtime.join(BUNDLE).join("abc").exists());
    }

    #[test]
    fn default_engine_resolves_prepared_files_and_keeps_custom_engines() {
        let scratch = tempfile::tempdir().unwrap();
        let runtime = scratch.path().join("runtime");
        let installed = &runtime.join(BUNDLE);
        let bundle = scratch.path().join("bundle");
        fs::create_dir_all(&bundle).unwrap();
        let bytes = b"engine fixture";
        fs::write(bundle.join(ENGINE), bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(bytes));
        let selected = installed.join("new").join(ENGINE);
        assert!(should_select("", installed, &selected));
        assert!(!should_select("../my-engine", installed, &selected));
        let prior = installed.join("old").join(ENGINE);
        assert!(should_select(prior.to_str().unwrap(), installed, &selected));
        assert_eq!(
            install(
                &runtime,
                &bundle,
                "new",
                &[File {
                    path: ENGINE,
                    sha256: &hash
                }]
            )
            .unwrap(),
            selected
        );
        assert!(!should_select(
            selected.to_str().unwrap(),
            installed,
            &selected
        ));

        let resources = super::super::game_files(&runtime, GAME_VERSION);
        fs::create_dir_all(&resources).unwrap();
        fs::write(resources.join("horizon-resources.json"), "{}").unwrap();
        let mut config = Config::default();
        config.engine.path = selected.to_str().unwrap().to_owned();
        let dir = scratch.path().join("server");
        let program = horizon_server_launch::program_in(&config, &dir, None).unwrap();
        assert_eq!(program, selected);
        let found = horizon_server_launch::resources(&config, &dir, Some(&program)).unwrap();
        assert_eq!(
            fs::canonicalize(found).unwrap(),
            fs::canonicalize(resources).unwrap()
        );
    }
}
