use super::{error, lock, read_entry, write_properties, LOG};
use crate::i18n::{tr, trf};
use crate::java;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

static RUNS: LazyLock<Mutex<HashMap<PathBuf, Arc<Run>>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Stopped,
    Preparing(String),
    Running,
    Stopping,
    Failed(String),
}

impl Phase {
    pub fn active(&self) -> bool {
        !matches!(self, Self::Stopped | Self::Failed(_))
    }
    pub fn label(&self) -> &str {
        match self {
            Self::Stopped => tr("Stopped"),
            Self::Preparing(note) => note,
            Self::Running => tr("Running"),
            Self::Stopping => tr("Stopping"),
            Self::Failed(_) => tr("Server failed to start or exited with an error"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub phase: Phase,
    pub console: Vec<String>,
    pub eula: Option<bool>,
}

struct Run {
    phase: Mutex<Phase>,
    input: SyncSender<String>,
    stop: AtomicBool,
    stop_flushed: Mutex<bool>,
    stopped: Condvar,
}

impl Run {
    fn phase(&self) -> Phase {
        self.phase.lock().unwrap().clone()
    }

    fn prepare(&self, note: String) {
        let mut phase = self.phase.lock().unwrap();
        if !self.stop.load(Relaxed) {
            *phase = Phase::Preparing(note);
        }
    }

    fn stop(&self) {
        let mut phase = self.phase.lock().unwrap();
        if phase.active() {
            self.stop.store(true, Relaxed);
            *phase = Phase::Stopping;
        }
    }

    fn flushed(&self) {
        *self.stop_flushed.lock().unwrap() = true;
        self.stopped.notify_all();
    }
}

fn get(dir: &Path) -> Option<Arc<Run>> {
    RUNS.lock().unwrap().get(dir).cloned()
}

fn console_tail(path: &Path) -> Vec<String> {
    let read = || -> std::io::Result<Vec<String>> {
        let mut file = File::open(path)?;
        let offset = file.metadata()?.len().saturating_sub(32 << 10);
        file.seek(SeekFrom::Start(offset))?;
        let mut tail = Vec::new();
        file.take(32 << 10).read_to_end(&mut tail)?;
        let text = String::from_utf8_lossy(&tail);
        let text = if offset == 0 {
            text.as_ref()
        } else {
            text.split_once('\n').map_or("", |(_, rest)| rest)
        };
        let mut lines: Vec<_> = text
            .lines()
            .rev()
            .take(90)
            .map(|line| {
                line.chars()
                    .take(512)
                    .filter(|ch| !ch.is_control() || *ch == '\t')
                    .collect()
            })
            .collect();
        lines.reverse();
        Ok(lines)
    };
    read().unwrap_or_default()
}

pub fn snapshot(dir: &Path) -> Snapshot {
    Snapshot {
        phase: get(dir).map_or(Phase::Stopped, |run| run.phase()),
        console: console_tail(&dir.join(LOG)),
        eula: Some(crate::backend::eula_agreed(dir)),
    }
}

pub fn start(dir: &Path) -> Result<(), String> {
    let dir = dir.canonicalize().map_err(error)?;
    let mut running = RUNS.lock().unwrap();
    if running.get(&dir).is_some_and(|run| run.phase().active()) {
        return Err(tr("This Java server is already starting or running.").into());
    }
    let (input, messages) = sync_channel(16);
    let run = Arc::new(Run {
        phase: Mutex::new(Phase::Preparing(tr("Preparing Java server…").into())),
        input,
        stop: AtomicBool::new(false),
        stop_flushed: Mutex::new(false),
        stopped: Condvar::new(),
    });
    running.insert(dir.clone(), run.clone());
    std::thread::spawn(move || {
        let result = run_server(&dir, &run, messages);
        let phase = match result {
            Ok(()) => Phase::Stopped,
            Err(_) if run.stop.load(Relaxed) => Phase::Stopped,
            Err(e) => Phase::Failed(e),
        };
        *run.phase.lock().unwrap() = phase;
        run.flushed();
    });
    Ok(())
}

fn run_server(dir: &Path, run: &Run, messages: Receiver<String>) -> Result<(), String> {
    let _lock = lock(dir)?;
    let entry = read_entry(dir.to_owned())?;
    let profile = entry.profile;
    if !crate::backend::eula_agreed(dir) {
        return Err(tr("Running a server needs your agreement to the Minecraft EULA.").into());
    }
    let need = java::Need {
        major: profile.java_major,
        component: profile.java_component.clone(),
    };
    let runtime = match java::pick(
        &need,
        None,
        &java::mojang_runtimes(&java::runtimes_dir()),
        &java::installed(),
    )? {
        Some(runtime) => runtime,
        None => {
            run.prepare(trf(
                "Downloading Java {major}…",
                &[("major", &need.major.to_string())],
            ));
            java::install_with_cancel(&need, &run.stop, &|note| run.prepare(note))?
        }
    };
    if run.stop.load(Relaxed) {
        return Ok(());
    }
    let jar = profile.download.install(dir, &|progress| {
        let percent = format!("{:.0}", progress.clamp(0., 1.) * 100.);
        run.prepare(trf(
            "Downloading server JAR · {percent}%",
            &[("percent", &percent)],
        ));
    })?;
    if run.stop.load(Relaxed) {
        return Ok(());
    }
    write_properties(dir, &profile)?;
    let log = dir.join(LOG);
    if log.is_symlink() {
        return Err(tr("Choose an unlinked Java server log file.").into());
    }
    let output = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(log)
        .map_err(error)?;
    let errors = output.try_clone().map_err(error)?;
    let mut launcher = Command::new(if cfg!(windows) {
        runtime.home.join("bin/java.exe")
    } else {
        runtime.java()
    });
    launcher
        .current_dir(dir)
        .arg("-Xms512M")
        .arg(format!("-Xmx{}M", profile.settings.memory_mib))
        .arg("-jar")
        .arg(jar)
        .arg("nogui")
        .stdin(Stdio::piped())
        .stdout(output)
        .stderr(errors);
    crate::process::hide_console(&mut launcher);
    let child = launcher.spawn().map_err(|e| {
        trf(
            "Could not start Java {major}. {error}",
            &[
                ("major", &need.major.to_string()),
                ("error", &e.to_string()),
            ],
        )
    })?;
    supervise(child, run, messages)
}

fn supervise(mut child: Child, run: &Run, messages: Receiver<String>) -> Result<(), String> {
    let mut input = child.stdin.take();
    {
        let mut phase = run.phase.lock().unwrap();
        if !run.stop.load(Relaxed) {
            *phase = Phase::Running;
        }
    }
    let mut stopping = false;
    loop {
        if let Some(status) = child.try_wait().map_err(error)? {
            return if status.success() {
                Ok(())
            } else {
                Err(trf(
                    "Java exited with {status}. Check the server console.",
                    &[("status", &status.to_string())],
                ))
            };
        }
        if !stopping && run.stop.load(Relaxed) {
            if let Some(mut stream) = input.take() {
                let _ = stream.write_all(b"stop\n").and_then(|()| stream.flush());
            }
            run.flushed();
            stopping = true;
        }
        match messages.recv_timeout(Duration::from_millis(150)) {
            Ok(line) => {
                if let Some(stream) = &mut input {
                    if writeln!(stream, "{line}")
                        .and_then(|()| stream.flush())
                        .is_err()
                    {
                        input = None;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => run.stop(),
        }
    }
}

pub fn stop(dir: &Path) {
    if let Some(run) = get(dir) {
        run.stop();
    }
}

pub fn command(dir: &Path, line: &str) -> Result<(), String> {
    let line = line.trim().trim_start_matches('/');
    if line.is_empty() || line.len() > 1024 || line.chars().any(char::is_control) {
        return Err(tr("Enter one console command.").into());
    }
    let run = get(dir)
        .filter(|run| run.phase() == Phase::Running)
        .ok_or_else(|| tr("Start the Java server first.").to_string())?;
    if line.eq_ignore_ascii_case("stop") {
        run.stop();
        return Ok(());
    }
    run.input
        .try_send(line.to_owned())
        .map_err(|_| tr("The Java console is busy. Try again.").to_string())
}

/// Flush requests before quitting. Java writes to a file, so it can finish saving after the window closes.
pub fn stop_on_quit() {
    let runs: Vec<_> = RUNS.lock().unwrap().values().cloned().collect();
    let deadline = Instant::now() + Duration::from_secs(2);
    let started: Vec<_> = runs
        .iter()
        .filter(|run| matches!(run.phase(), Phase::Running | Phase::Stopping))
        .collect();
    for run in &runs {
        run.stop();
    }
    for run in started {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let guard = run.stop_flushed.lock().unwrap();
        let _ = run
            .stopped
            .wait_timeout_while(guard, remaining, |sent| !*sent);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[test]
    fn java_console_sends_commands_and_flushes_a_stop_before_shutdown() {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("while IFS= read -r line; do printf '%s\\n' \"$line\"; [ \"$line\" != stop ] || exit 0; done; exit 7")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (sender, messages) = sync_channel(16);
        let run = Arc::new(Run {
            phase: Mutex::new(Phase::Preparing("test".into())),
            input: sender,
            stop: AtomicBool::new(false),
            stop_flushed: Mutex::new(false),
            stopped: Condvar::new(),
        });
        let runner = run.clone();
        let supervisor = std::thread::spawn(move || supervise(child, &runner, messages));
        run.input.send("say hello".into()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut line = String::new();
            while output.read_line(&mut line).unwrap_or_default() != 0 {
                if tx.send(std::mem::take(&mut line)).is_err() {
                    break;
                }
            }
        });
        let first = rx.recv_timeout(Duration::from_secs(3));
        run.stop();
        let last = rx.recv_timeout(Duration::from_secs(3));
        assert_eq!(first.unwrap(), "say hello\n");
        assert_eq!(last.unwrap(), "stop\n");
        assert!(supervisor.join().unwrap().is_ok());
        reader.join().unwrap();
        assert!(*run.stop_flushed.lock().unwrap());
    }
}
