//! Account-scoped actions in the launcher appearance editor.
use super::*;
use account::profile_edit::{self, Cape, Edit};

#[derive(Default)]
pub(super) struct Editor {
    capes: Option<Vec<Cape>>,
    name_open: bool,
    host_name_open: bool,
}

#[derive(Clone)]
enum ProfileJob {
    Minecraft(Edit),
    LocalName(String),
    HostNickname(String),
}

impl Launcher {
    fn profile_job(&mut self, uuid: String, job: ProfileJob, cx: &mut Context<Self>) {
        let Some(generation) = self.begin_auth_job(&uuid) else {
            return;
        };
        if let Some(panel) = self.skin.as_mut().filter(|panel| panel.key == uuid) {
            panel.note = None;
        }
        let who = uuid.clone();
        let (task_result, note) = match job {
            ProfileJob::Minecraft(edit) => {
                let note = if matches!(edit, Edit::Read) {
                    "Loaded Minecraft.net capes."
                } else {
                    "Updated your Minecraft.net profile."
                };
                (
                    cx.background_executor()
                        .spawn(async move { profile_edit::apply(&who, edit).map(Some) }),
                    note,
                )
            }
            ProfileJob::LocalName(name) => (
                cx.background_executor()
                    .spawn(async move { profile_edit::local_name(&who, &name).map(|()| None) }),
                "Saved your local player name.",
            ),
            ProfileJob::HostNickname(name) => (
                cx.background_executor()
                    .spawn(async move { profile_edit::host_nickname(&who, &name).map(|()| None) }),
                "Saved your Horizon host nickname.",
            ),
        };
        cx.spawn(async move |this, cx| {
            let result = task_result.await;
            let _ = this.update(cx, |this, cx| {
                if this.auth_busy.get(&uuid) != Some(&generation) {
                    return;
                }
                this.auth_busy.remove(&uuid);
                this.auth_progress.remove(&uuid);
                this.accounts = Accounts::load();
                this.load_profile_heads();
                if let Some(panel) = this.skin.as_mut().filter(|panel| panel.key == uuid) {
                    panel.note = Some(result.map(|capes| {
                        if let Some(capes) = capes {
                            panel.profile.capes = Some(capes);
                        }
                        tr(note).to_owned()
                    }));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn change_profile_name(
        &mut self,
        uuid: String,
        local: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .servers
            .value(Field::AccountPlayerName)
            .trim()
            .to_owned();
        if !account::valid_offline_name(&name) {
            if let Some(panel) = &mut self.skin {
                panel.note = Some(Err(tr(
                    "Use 3–16 letters, digits or underscores for the player name.",
                )
                .into()));
            }
            cx.notify();
            return;
        }
        if local {
            self.profile_job(uuid, ProfileJob::LocalName(name), cx);
            return;
        }
        let title = trf("Change your Minecraft name to {name}?", &[("name", &name)]);
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            &title,
            Some(tr("Minecraft.net sets a cooldown after a name change.")),
            &[tr("Cancel"), tr("Change name")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if matches!(answer.await, Ok(1)) {
                let _ = this.update(cx, |this, cx| {
                    this.profile_job(uuid, ProfileJob::Minecraft(Edit::Name(name)), cx)
                });
            }
        })
        .detach();
    }

    pub(super) fn minecraft_profile_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let panel = self.skin.as_ref()?;
        let account = self
            .accounts
            .accounts
            .iter()
            .find(|account| account.uuid == panel.key)?
            .clone();
        let t = self.theme;
        let local = account.is_local_microsoft();
        let busy = self.auth_busy.contains_key(&account.uuid);
        let actions = |id: SharedString,
                       label: SharedString,
                       job: ProfileJob,
                       enabled: bool,
                       cx: &mut Context<Self>| {
            let action = button(id, label, Kind::Secondary, &t);
            let uuid = account.uuid.clone();
            if busy || !enabled {
                disabled(action)
            } else {
                action.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.profile_job(uuid.clone(), job.clone(), cx)
                }))
            }
        };
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .border_t_1()
            .border_color(t.rule)
            .pt(px(12.));
        if local {
            section = section.child(caps(tr("Xbox profile")).text_color(t.muted));
            if let Some(tag) = account.gamertag() {
                section = section.child(text(theme::CAPTION).text_color(t.muted).child(trf(
                    "Xbox gamertag {tag} · plays as {name}",
                    &[("tag", tag), ("name", &account.name)],
                )));
            }
        } else {
            let look = self.accounts.look(&account.uuid);
            let skin_file = skins::files(&skins::dir(), &account.uuid).0;
            section = section
                .child(caps(tr("Minecraft.net profile")).text_color(t.muted))
                .child(text(theme::CAPTION).text_color(t.muted).child(tr(
                    "Upload your selected skin or equip a cape from your Minecraft.net collection.",
                )))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .child(actions(
                            "official-upload".into(),
                            "Upload skin".into(),
                            ProfileJob::Minecraft(Edit::Skin(skin_file, look.model)),
                            look.skin,
                            cx,
                        ))
                        .child(actions(
                            "official-reset".into(),
                            "Reset skin".into(),
                            ProfileJob::Minecraft(Edit::ResetSkin),
                            true,
                            cx,
                        ))
                        .child(actions(
                            "official-capes".into(),
                            "Load owned capes".into(),
                            ProfileJob::Minecraft(Edit::Read),
                            true,
                            cx,
                        ))
                        .child(actions(
                            "official-no-cape".into(),
                            "Hide Minecraft cape".into(),
                            ProfileJob::Minecraft(Edit::Cape(None)),
                            account.cape.is_some(),
                            cx,
                        )),
                );
            if let Some(capes) = &panel.profile.capes {
                if capes.is_empty() {
                    section = section.child(
                        text(theme::CAPTION)
                            .text_color(t.muted)
                            .child(tr("This Minecraft profile has no capes.")),
                    );
                } else {
                    let mut list = div().flex().flex_wrap().gap(px(6.));
                    for (index, cape) in capes.iter().enumerate() {
                        let title = if cape.active {
                            trf("{cape} · equipped", &[("cape", &cape.title)])
                        } else {
                            cape.title.clone()
                        };
                        list = list.child(actions(
                            format!("official-cape-{index}").into(),
                            title.into(),
                            ProfileJob::Minecraft(Edit::Cape(Some(cape.id.clone()))),
                            !cape.active,
                            cx,
                        ));
                    }
                    section = section.child(list);
                }
            }
        }
        let name_open = panel.profile.name_open;
        let name = account.name.clone();
        section = section.child(
            div().flex().child(
                button(
                    "profile-name-toggle",
                    "Change name · Experimental",
                    Kind::Ghost,
                    &t,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(panel) = this.skin.as_mut() {
                        panel.profile.name_open = !panel.profile.name_open;
                        if panel.profile.name_open {
                            this.servers
                                .text(Field::AccountPlayerName)
                                .set(name.clone());
                        }
                    }
                    cx.notify();
                })),
            ),
        );
        if name_open {
            let field = self.field(Field::AccountPlayerName, "Player name", 205., cx);
            let change = button(
                "profile-name-save",
                if local {
                    "Save local name"
                } else {
                    "Change Minecraft name"
                },
                Kind::Secondary,
                &t,
            );
            let uuid = account.uuid.clone();
            let change = if busy {
                disabled(change)
            } else {
                change.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.change_profile_name(uuid.clone(), local, window, cx)
                }))
            };
            let mut controls = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .child(field)
                .child(change);
            if local {
                controls = controls
                    .child(actions(
                        "profile-name-default".into(),
                        "Use Xbox name".into(),
                        ProfileJob::LocalName(String::new()),
                        account.gamertag().is_some(),
                        cx,
                    ))
                    .child(
                        button(
                            "profile-name-xbox",
                            "Change gamertag on Xbox",
                            Kind::Ghost,
                            &t,
                        )
                        .on_click(|_, _, cx| {
                            cx.open_url(horizon_addresses::XBOX_GAMERTAG_SETTINGS)
                        }),
                    );
            }
            section = section
                .child(text(theme::CAPTION).text_color(t.muted).child(tr(if local {
                    "This name is used for offline play. Worlds and servers can treat a new offline name as a different player."
                } else {
                    "This changes your Minecraft: Java Edition profile name on Minecraft.net."
                })))
                .child(controls);
        }
        if !local {
            let host_name_open = self
                .skin
                .as_ref()
                .is_some_and(|panel| panel.profile.host_name_open);
            let saved = self.accounts.host_nicknames.get(&account.uuid).cloned();
            let current = saved.clone().unwrap_or_default();
            section = section.child(
                div().flex().child(
                    button(
                        "host-nickname-toggle",
                        "Host nickname · Experimental",
                        Kind::Ghost,
                        &t,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            if let Some(panel) = &mut this.skin {
                                panel.profile.host_name_open = !panel.profile.host_name_open;
                                if panel.profile.host_name_open {
                                    this.servers
                                        .text(Field::AccountHostNickname)
                                        .set(current.clone());
                                }
                            }
                            cx.notify();
                        },
                    )),
                ),
            );
            if host_name_open {
                let uuid = account.uuid.clone();
                let save = button("host-nickname-save", "Save nickname", Kind::Secondary, &t);
                let save = if busy {
                    disabled(save)
                } else {
                    save.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let name = this.servers.value(Field::AccountHostNickname).to_owned();
                        this.profile_job(uuid.clone(), ProfileJob::HostNickname(name), cx);
                    }))
                };
                section = section
                    .child(text(theme::CAPTION).text_color(t.muted).child(tr(
                        "Shown in chat and the player list on Horizon hosts that allow guests. Your Minecraft account and its skin and cape are kept. Leave it blank to use your Minecraft name.",
                    )))
                    .child(div().flex().flex_wrap().items_center().gap(px(6.))
                        .child(self.field(Field::AccountHostNickname, "Nickname", 205., cx))
                        .child(save));
            } else if let Some(name) = saved {
                section = section.child(text(theme::CAPTION).text_color(t.muted).child(name));
            }
        }
        if busy {
            section = section.child(
                text(theme::CAPTION)
                    .text_color(t.muted)
                    .child(tr("Account operation in progress…")),
            );
        }
        Some(section)
    }
}
