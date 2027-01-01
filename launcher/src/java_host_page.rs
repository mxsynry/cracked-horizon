use super::*;
use crate::servers_page::Field;
use horizon_launcher::servers::{java_host as host, EULA_URL};
use host::{Entry, NewServer, Phase, Settings, Snapshot, Software};
use std::path::PathBuf;
use std::time::Duration;

const CHOICES: [(Software, &str); 4] = [
    (Software::Vanilla, "Vanilla"),
    (Software::Fabric, "Fabric"),
    (Software::Paper, "Paper"),
    (Software::Local, "Local JAR"),
];

#[derive(Default)]
struct Draft {
    software: Software,
    parent: Option<PathBuf>,
    jar: Option<PathBuf>,
    eula: bool,
    offline: bool,
}

#[derive(Default)]
pub(super) struct Hosting {
    pub(super) active: bool,
    loaded: bool,
    folders: Vec<Entry>,
    open: Option<PathBuf>,
    draft: Option<Draft>,
    settings: Option<bool>,
    snapshot: Snapshot,
    watching: Option<(PathBuf, u64)>,
    watch_index: u64,
    busy: Option<&'static str>,
    error: Option<String>,
    note: Option<String>,
    backup: Option<PathBuf>,
    console_scroll: Scrollbar,
}

impl Hosting {
    pub(super) fn new() -> Self {
        Self {
            active: std::env::var("HORIZON_LAUNCHER_PAGE").as_deref() == Ok("java-host"),
            ..Self::default()
        }
    }

    fn selected(&self) -> Option<&Entry> {
        self.folders
            .iter()
            .find(|entry| Some(&entry.dir) == self.open.as_ref())
    }

    fn show(&mut self, dir: PathBuf) {
        if self.open.as_ref() != Some(&dir) {
            self.snapshot = Default::default();
            self.console_scroll = Default::default();
        }
        self.open = Some(dir);
        self.settings = None;
        self.draft = None;
        self.error = None;
        self.note = None;
        self.backup = None;
    }

    fn keep(&mut self, entry: Entry) {
        self.show(entry.dir.clone());
        if let Some(old) = self.folders.iter_mut().find(|old| old.dir == entry.dir) {
            *old = entry;
        } else {
            self.folders.push(entry);
        }
    }
}

fn host_label(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(text(theme::CAPTION).child(tr(label)))
        .child(control)
}

impl Launcher {
    fn java_host_job<T: Send + 'static>(
        &mut self,
        status: &'static str,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        success: impl FnOnce(&mut Self, T) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.java_hosts.busy.is_some() {
            return;
        }
        self.java_hosts.busy = Some(status);
        self.java_hosts.error = None;
        self.java_hosts.note = None;
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |launcher, cx| {
                launcher.java_hosts.busy = None;
                match result {
                    Ok(value) => success(launcher, value),
                    Err(error) => launcher.java_hosts.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn watch_java_host(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.java_hosts.open.clone() else {
            return;
        };
        if self
            .java_hosts
            .watching
            .as_ref()
            .is_some_and(|(path, _)| path == &dir)
        {
            return;
        }
        self.java_hosts.watch_index = self.java_hosts.watch_index.wrapping_add(1);
        let index = self.java_hosts.watch_index;
        self.java_hosts.watching = Some((dir.clone(), index));
        cx.spawn(async move |this, cx| loop {
            let path = dir.clone();
            let snapshot = cx
                .background_executor()
                .spawn(async move { host::snapshot(&path) })
                .await;
            let visible = this
                .update(cx, |this, cx| {
                    if this.java_hosts.watch_index != index {
                        return false;
                    }
                    if !this.java_host_visible() || this.java_hosts.open.as_ref() != Some(&dir) {
                        this.java_hosts.watching = None;
                        return false;
                    }
                    if this.java_hosts.snapshot != snapshot {
                        if this.java_hosts.snapshot.console != snapshot.console {
                            this.java_hosts.console_scroll.handle.scroll_to_bottom();
                        }
                        this.java_hosts.snapshot = snapshot;
                        cx.notify();
                    }
                    true
                })
                .unwrap_or(false);
            if !visible {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
        })
        .detach();
    }

    fn java_host_fields(&mut self, settings: Settings) {
        self.servers
            .text(Field::JavaHostPort)
            .set(settings.port.to_string());
        self.servers
            .text(Field::JavaHostMemory)
            .set(settings.memory_mib.to_string());
    }

    fn new_java_host(&mut self) {
        self.java_hosts.draft = Some(Draft::default());
        self.java_hosts.error = None;
        self.java_hosts.note = None;
        self.java_hosts.backup = None;
        self.servers
            .text(Field::JavaHostName)
            .set(tr("My Java server").to_owned());
        self.servers
            .text(Field::JavaHostVersion)
            .set("latest".into());
        self.java_host_fields(Settings::default());
    }

    fn java_host_settings(&self, verified: bool) -> Result<Settings, String> {
        Settings::parse(
            self.servers.value(Field::JavaHostPort),
            self.servers.value(Field::JavaHostMemory),
            verified,
        )
    }

    fn create_java_host(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = &self.java_hosts.draft else {
            return;
        };
        let settings = match self.java_host_settings(!draft.offline) {
            Ok(settings) => settings,
            Err(error) => {
                self.java_hosts.error = Some(error);
                cx.notify();
                return;
            }
        };
        let spec = NewServer {
            name: self.servers.value(Field::JavaHostName).trim().to_owned(),
            minecraft: self.servers.value(Field::JavaHostVersion).trim().to_owned(),
            software: draft.software,
            settings,
            parent: draft.parent.clone(),
            local_jar: draft.jar.clone(),
            eula: draft.eula,
        };
        self.java_host_job(
            "Creating Java server…",
            move || host::create(spec),
            |this, entry| this.java_hosts.keep(entry),
            cx,
        );
    }

    fn pick_java_host_path(&mut self, pick: Pick, cx: &mut Context<Self>) {
        let folder = matches!(pick, Pick::Parent | Pick::Open);
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some(tr("Choose").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                match pick {
                    Pick::Open => this.java_host_job(
                        "Opening server folder…",
                        move || host::open(&path),
                        |this, entry| this.java_hosts.keep(entry),
                        cx,
                    ),
                    Pick::Restore => this.java_host_job(
                        "Restoring a server copy…",
                        move || host::restore(&path),
                        |this, entry| this.java_hosts.keep(entry),
                        cx,
                    ),
                    Pick::Parent | Pick::Jar => {
                        if let Some(draft) = &mut this.java_hosts.draft {
                            if pick == Pick::Parent {
                                draft.parent = Some(path);
                            } else {
                                draft.jar = Some(path);
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn java_host_command(&mut self) {
        let Some(dir) = self.java_hosts.open.clone() else {
            return;
        };
        let line = self.servers.value(Field::JavaHostCommand);
        match host::command(&dir, line) {
            Ok(()) => {
                self.servers.text(Field::JavaHostCommand).take();
                self.java_hosts.error = None;
            }
            Err(error) => self.java_hosts.error = Some(error),
        }
    }

    pub(super) fn java_hosts_page(&mut self, cx: &mut Context<Self>) -> Div {
        if !self.java_hosts.loaded {
            self.java_hosts.loaded = true;
            self.java_host_job(
                "Reading Java server folders…",
                host::list,
                |this, folders| {
                    let first = folders.first().map(|entry| entry.dir.clone());
                    this.java_hosts.folders = folders;
                    if let Some(dir) = first {
                        this.java_hosts.show(dir);
                    }
                },
                cx,
            );
        }
        self.watch_java_host(cx);
        let t = self.theme;
        let working = self.java_hosts.busy.is_some();
        let header =
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .items_center()
                .gap(px(12.))
                .child(text(theme::HEADING).child(tr("Java servers")))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(
                            button("java-host-open", "Add existing server…", Kind::Ghost, &t)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.java_hosts.busy.is_none() {
                                        this.pick_java_host_path(Pick::Open, cx);
                                    }
                                })),
                        )
                        .child(
                            button("java-host-restore", "Restore backup…", Kind::Ghost, &t)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.java_hosts.busy.is_none() {
                                        this.pick_java_host_path(Pick::Restore, cx);
                                    }
                                })),
                        )
                        .when(self.java_hosts.draft.is_none(), |row| {
                            row.child(
                                button("java-host-create", "Create server", Kind::Primary, &t)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.java_hosts.busy.is_none() {
                                            this.new_java_host();
                                            cx.notify();
                                        }
                                    })),
                            )
                        }),
                );
        let content = if self.java_hosts.draft.is_some() {
            self.java_host_create_form(cx)
        } else if let Some(selected) = self.java_hosts.selected().cloned() {
            self.java_host_detail(selected, cx)
        } else if working {
            div()
        } else {
            plate(&t).p(px(18.)).flex().flex_col().gap(px(6.))
                .child(text(theme::LABEL).child(tr("Host a Java Edition server")))
                .child(text(theme::UI).text_color(t.ink_soft).child(tr("Create a Vanilla, Fabric or Paper server, or use a runnable server JAR you already have.")))
        };
        let list = self
            .java_hosts
            .folders
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let selected = self.java_hosts.open.as_ref() == Some(&entry.dir)
                    && self.java_hosts.draft.is_none();
                let dir = entry.dir.clone();
                button(
                    SharedString::from(format!("java-host-folder-{index}")),
                    entry.profile.name.clone(),
                    if selected {
                        Kind::Secondary
                    } else {
                        Kind::Ghost
                    },
                    &t,
                )
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.java_hosts.busy.is_none() {
                        this.java_hosts.show(dir.clone());
                        cx.notify();
                    }
                }))
            })
            .collect::<Vec<_>>();
        let narrow = self.window_width < 1120.;
        let body = div()
            .flex()
            .when(narrow, |d| d.flex_col())
            .gap(px(12.))
            .when(!list.is_empty(), |d| {
                d.child(
                    plate(&t)
                        .px(px(10.))
                        .py(px(8.))
                        .flex_none()
                        .when(!narrow, |d| d.w(px(208.)))
                        .flex()
                        .when(!narrow, |d| d.flex_col())
                        .flex_wrap()
                        .gap(px(4.))
                        .children(list),
                )
            })
            .child(content.flex_1().min_w_0());
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(header)
            .children(self.java_hosts.busy.map(|status| {
                text(theme::CAPTION)
                    .text_color(t.ink_soft)
                    .child(tr(status))
            }))
            .children(
                self.java_hosts
                    .error
                    .as_ref()
                    .map(|error| notice(error.clone(), &t)),
            )
            .children(
                self.java_hosts
                    .note
                    .as_ref()
                    .map(|note| text(theme::UI).text_color(t.ink_soft).child(note.clone())),
            )
            .children(self.java_hosts.backup.clone().map(|path| {
                button(
                    "java-host-backup-show",
                    "Show backup in folder",
                    Kind::Secondary,
                    &t,
                )
                .on_click(move |_, _, cx| cx.reveal_path(&path))
            }))
            .child(body)
    }

    fn java_host_create_form(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let draft = self.java_hosts.draft.as_ref().unwrap();
        let (software, eula, offline) = (draft.software, draft.eula, draft.offline);
        let folder = draft.parent.as_ref().map(|p| p.display().to_string());
        let jar = draft
            .jar
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        let ready = eula
            && self.java_hosts.busy.is_none()
            && (software != Software::Local || jar.is_some());
        let weak = cx.entity().downgrade();
        let kinds = segments(
            "java-host-software",
            &CHOICES,
            software,
            &t,
            move |software, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(draft) = &mut this.java_hosts.draft {
                        draft.software = software;
                    }
                    cx.notify();
                });
            },
        );
        let new = button(
            "java-host-create-confirm",
            "Create server",
            Kind::Primary,
            &t,
        );
        let new = if ready {
            new.on_click(cx.listener(|this, _, _, cx| this.create_java_host(cx)))
        } else {
            disabled(new)
        };
        plate(&t)
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(text(theme::LABEL).child(tr("New Java server")))
            .child(host_label("Server software", div().flex().child(kinds)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(host_label(
                        "Server name",
                        self.field(Field::JavaHostName, tr("Server name"), 215., cx),
                    ))
                    .child(host_label(
                        "Minecraft version",
                        self.field(
                            Field::JavaHostVersion,
                            tr("Latest release or version ID"),
                            165.,
                            cx,
                        ),
                    )),
            )
            .when(software == Software::Local, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            button("java-host-jar", "Choose server JAR…", Kind::Secondary, &t)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_java_host_path(Pick::Jar, cx)
                                })),
                        )
                        .children(
                            jar.map(|name| text(theme::CAPTION).text_color(t.ink_soft).child(name)),
                        ),
                )
            })
            .child(self.java_host_connection_fields(offline, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button(
                            "java-host-parent",
                            "Choose storage folder…",
                            Kind::Ghost,
                            &t,
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| {
                                this.pick_java_host_path(Pick::Parent, cx)
                            }),
                        ),
                    )
                    .child(
                        text(theme::CAPTION)
                            .text_color(t.ink_soft)
                            .child(folder.unwrap_or_else(|| tr("Launcher data folder").into())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button(
                            "java-host-eula",
                            if eula {
                                "EULA accepted"
                            } else {
                                "Accept Minecraft EULA"
                            },
                            if eula { Kind::Secondary } else { Kind::Ghost },
                            &t,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(draft) = &mut this.java_hosts.draft {
                                draft.eula = !draft.eula;
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        button("java-host-eula-read", "Read EULA", Kind::Ghost, &t)
                            .on_click(|_, _, cx| cx.open_url(EULA_URL)),
                    ),
            )
            .child(div().flex().flex_wrap().gap(px(8.)).child(new).child(
                button("java-host-create-cancel", "Cancel", Kind::Ghost, &t).on_click(cx.listener(
                    |this, _, _, cx| {
                        if this.java_hosts.busy.is_none() {
                            this.java_hosts.draft = None;
                            this.java_hosts.error = None;
                            cx.notify();
                        }
                    },
                )),
            ))
    }

    fn java_host_connection_fields(&mut self, offline: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let weak = cx.entity().downgrade();
        let access = segments(
            "java-host-access",
            &[(false, "Verified"), (true, "Offline")],
            offline,
            &t,
            move |offline, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(edit) = &mut this.java_hosts.settings {
                        *edit = offline;
                    } else if let Some(draft) = &mut this.java_hosts.draft {
                        draft.offline = offline;
                    }
                    cx.notify();
                });
            },
        );
        div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .child(host_label(
                "Port",
                self.field(Field::JavaHostPort, "25565", 85., cx),
            ))
            .child(host_label(
                "Memory (MiB)",
                self.field(Field::JavaHostMemory, "2048", 105., cx),
            ))
            .child(host_label("Player access", access))
    }

    fn java_host_detail(&mut self, entry: Entry, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let working = self.java_hosts.busy.is_some();
        let needs_eula = self.java_hosts.snapshot.eula == Some(false);
        let phase = &self.java_hosts.snapshot.phase;
        let active = phase.active();
        let running = *phase == Phase::Running;
        let dir = entry.dir;
        let start_dir = dir.clone();
        let address = format!("127.0.0.1:{}", entry.profile.settings.port);
        let settings = entry.profile.settings;
        let software = tr(entry.profile.software.label());
        let badge = [software, &entry.profile.minecraft, &entry.profile.build]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let start = match phase {
            Phase::Preparing(_) => "Cancel start",
            Phase::Running | Phase::Stopping => "Stop server",
            _ => "Start server",
        };
        let action = button("java-host-run", start, Kind::Primary, &t);
        let action = if working || *phase == Phase::Stopping || needs_eula {
            disabled(action)
        } else {
            action.on_click(cx.listener(move |this, _, _, cx| {
                if active {
                    host::stop(&start_dir);
                    this.java_hosts.snapshot.phase = Phase::Stopping;
                } else {
                    match host::start(&start_dir) {
                        Ok(()) => {
                            this.java_hosts.snapshot.phase =
                                Phase::Preparing(tr("Preparing Java server…").into());
                            this.java_hosts.settings = None;
                            this.java_hosts.error = None;
                        }
                        Err(error) => this.java_hosts.error = Some(error),
                    }
                }
                cx.notify();
            }))
        };
        let error = match phase {
            Phase::Failed(error) => Some(error.clone()),
            _ => None,
        };
        let status = phase.label().to_owned();
        let backup_dir = dir.clone();
        let eula_dir = dir.clone();
        let eula = needs_eula.then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .child(
                    button(
                        "java-host-existing-eula",
                        "Accept Minecraft EULA",
                        Kind::Secondary,
                        &t,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let dir = eula_dir.clone();
                        this.java_host_job(
                            "Saving EULA agreement…",
                            move || host::agree_eula(&dir),
                            |this, ()| {
                                this.java_hosts.snapshot.eula = Some(true);
                            },
                            cx,
                        );
                    })),
                )
                .child(
                    button("java-host-existing-eula-read", "Read EULA", Kind::Ghost, &t)
                        .on_click(|_, _, cx| cx.open_url(EULA_URL)),
                )
        });
        let settings_button = button("java-host-settings", "Settings", Kind::Ghost, &t);
        let backup = button("java-host-backup", "Back up", Kind::Ghost, &t);
        let settings_button = if active || working {
            disabled(settings_button)
        } else {
            settings_button.on_click(cx.listener(move |this, _, _, cx| {
                if this.java_hosts.settings.is_some() {
                    this.java_hosts.settings = None;
                } else {
                    this.java_host_fields(settings);
                    this.java_hosts.settings = Some(!settings.verified);
                }
                cx.notify();
            }))
        };
        let backup = if active || working {
            disabled(backup)
        } else {
            backup.on_click(cx.listener(move |this, _, _, cx| {
                let dir = backup_dir.clone();
                this.java_host_job(
                    "Backing up Java server…",
                    move || host::backup(&dir),
                    |this, path| {
                        this.java_hosts.backup = Some(path);
                        this.java_hosts.note = Some(tr("Java server backup saved.").into());
                    },
                    cx,
                );
            }))
        };
        let destination = dir.clone();
        let settings_form = self.java_hosts.settings.map(|offline| {
            let save = button("java-host-save", "Save settings", Kind::Secondary, &t);
            let save = if working {
                disabled(save)
            } else {
                save.on_click(cx.listener(move |this, _, _, cx| {
                    match this.java_host_settings(!offline) {
                        Ok(settings) => {
                            let dir = destination.clone();
                            this.java_host_job(
                                "Saving server settings…",
                                move || host::save_settings(&dir, settings),
                                |this, entry| this.java_hosts.keep(entry),
                                cx,
                            );
                        }
                        Err(error) => {
                            this.java_hosts.error = Some(error);
                            cx.notify();
                        }
                    }
                }))
            };
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(self.java_host_connection_fields(offline, cx))
                .child(div().child(save))
        });
        let label = trf(
            "Java {major} · {memory} MiB · {access}",
            &[
                ("major", &entry.profile.java_major.to_string()),
                ("memory", &settings.memory_mib.to_string()),
                (
                    "access",
                    tr(if settings.verified {
                        "Verified"
                    } else {
                        "Offline"
                    }),
                ),
            ],
        );
        plate(&t)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(text(theme::HEADING).child(entry.profile.name))
                            .child(text(theme::CAPTION).text_color(t.ink_soft).child(badge)),
                    )
                    .child(action),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(text(theme::LABEL).child(status))
                    .child(text(theme::CAPTION).text_color(t.ink_soft).child(label)),
            )
            .children(error.map(|error| notice(error, &t)))
            .children(eula)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        button("java-host-address", "Copy local address", Kind::Ghost, &t)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                copy_to_clipboard(
                                    cx,
                                    gpui::ClipboardItem::new_string(address.clone()),
                                );
                                this.java_hosts.note =
                                    Some(trf("Copied {address}", &[("address", &address)]));
                                cx.notify();
                            })),
                    )
                    .child(
                        button("java-host-dir", "Open server folder", Kind::Ghost, &t)
                            .on_click(move |_, _, cx| glass_toast::open(cx, &dir)),
                    )
                    .child(
                        button("java-host-lan", "Copy LAN address", Kind::Ghost, &t).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.java_hosts.error = None;
                                if let Some(ip) = horizon_launcher::servers::lan_address() {
                                    let address =
                                        std::net::SocketAddr::new(ip, settings.port).to_string();
                                    copy_to_clipboard(
                                        cx,
                                        gpui::ClipboardItem::new_string(address.clone()),
                                    );
                                    this.java_hosts.note =
                                        Some(trf("Copied {address}", &[("address", &address)]));
                                } else {
                                    this.java_hosts.error =
                                        Some(tr("A LAN address is unavailable.").into());
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(settings_button)
                    .child(backup),
            )
            .children(settings_form)
            .child(self.java_host_console(running, cx))
    }

    fn java_host_console(&mut self, running: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let lines = self.java_hosts.snapshot.console.iter().map(|line| {
            text(theme::CAPTION)
                .text_color(t.ink_soft)
                .child(line.clone())
        });
        let console = div()
            .id("java-host-console")
            .track_scroll(&self.java_hosts.console_scroll.handle)
            .overflow_y_scroll()
            .max_h(px(210.))
            .min_h(px(60.))
            .p(px(8.))
            .rounded(px(6.))
            .bg(t.plate_soft)
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(lines);
        let send = button("java-host-console-send", "Send", Kind::Secondary, &t).on_click(
            cx.listener(|this, _, _, cx| {
                this.java_host_command();
                cx.notify();
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(text(theme::LABEL).child(tr("Server console")))
            .child(console)
            .when(running, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(self.field(Field::JavaHostCommand, tr("Server command"), 250., cx))
                        .child(send),
                )
            })
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Pick {
    Parent,
    Jar,
    Open,
    Restore,
}
