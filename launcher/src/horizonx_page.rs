use super::*;
use horizon_launcher::horizonx;

impl Launcher {
    pub(super) fn horizonx_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let selected = self
            .servers
            .open
            .as_ref()
            .and_then(|dir| self.servers.list.iter().find(|e| &e.dir == dir));
        let configured = self
            .servers
            .setting("engine", "path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let guest = self
            .servers
            .setting("proxy", "allow_guests")
            .and_then(Value::as_bool)
            == Some(true);
        let version = servers::engine::release().unwrap_or_default();
        let status = if selected.is_some_and(|e| e.host.is_some()) {
            tr("Remote server · engine managed by its host").into()
        } else if guest {
            tr("Horizon engine for guest access").into()
        } else if !configured.is_empty() && servers::engine::managed(configured) {
            trf(
                "HorizonX {version} · configured engine",
                &[("version", version)],
            )
        } else if !configured.is_empty() {
            tr("Custom engine configured").into()
        } else if !horizonx::SUPPORTED {
            tr("HorizonX hosting is unavailable on this platform. You can still join servers.")
                .into()
        } else if self.servers.engine_ready {
            trf(
                "HorizonX {version} · default engine",
                &[("version", version)],
            )
        } else {
            tr("Horizon hosting · use the full desktop package to enable HorizonX.").into()
        };
        let mut row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            .child(text(theme::CAPTION).text_color(t.ink_soft).child(status))
            .child(
                button(
                    "server-friends",
                    if self.servers.show_friends {
                        "Hide friends"
                    } else {
                        "Local friends"
                    },
                    Kind::Secondary,
                    &t,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.servers.show_friends = !this.servers.show_friends;
                    cx.notify();
                })),
            );
        if horizonx::COMPANION {
            if !self.servers.engine_ready && self.servers.busy.is_none() {
                row = row.child(
                    button("engine-import", "Install engine…", Kind::Primary, &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.choose_engine(cx)),
                    ),
                );
            }
            row = row.child(
                button(
                    "horizonx-companion",
                    if self.servers.show_companion {
                        "Hide companion"
                    } else {
                        "HorizonX app"
                    },
                    Kind::Ghost,
                    &t,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.servers.show_companion = !this.servers.show_companion;
                    if this.servers.show_companion {
                        this.refresh_horizonx();
                    }
                    cx.notify();
                })),
            );
        }
        let mut panel = div().flex().flex_col().gap(px(10.)).child(row);
        if self.servers.show_friends {
            panel = panel.child(self.friends_panel(cx));
        }
        if self.servers.show_companion {
            panel = panel.children(self.companion_panel(cx));
        }
        panel
    }

    fn choose_engine(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Choose an extracted HorizonX release").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = paths.await else {
                return;
            };
            let Some(root) = paths.pop() else { return };
            let _ = this.update(cx, |this, cx| {
                this.server_job(tr("Verifying HorizonX"), move |_| {
                    servers::engine::import(&root)?;
                    Ok(tr("HorizonX installed. Start a local server to use it.").into())
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn companion_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        if !horizonx::COMPANION {
            return None;
        }
        let t = self.theme;
        let installed = self.settings.horizonx_package.is_some();
        let label = if installed {
            "Open HorizonX"
        } else {
            "Open installed HorizonX…"
        };
        let mut actions = div().flex().flex_wrap().gap(px(8.)).child(
            button("horizonx-open", label, Kind::Secondary, &t).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    if let Some(package) = this.settings.horizonx_package.clone() {
                        this.servers.horizonx_note = horizonx::launch(&package).err();
                        this.refresh_horizonx();
                    } else {
                        this.choose_horizonx(cx);
                    }
                    cx.notify();
                },
            )),
        );
        actions = actions.child(
            button("horizonx-download", "Get HorizonX", Kind::Ghost, &t).on_click(|_, _, cx| {
                cx.open_url(horizon_addresses::HORIZONX_RELEASES);
            }),
        );
        if installed {
            actions = actions
                .child(
                    button("horizonx-change", "Open another copy…", Kind::Ghost, &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.choose_horizonx(cx)),
                    ),
                )
                .child(
                    button("horizonx-refresh", "Refresh server list", Kind::Ghost, &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.servers.horizonx_note = None;
                            this.refresh_horizonx();
                            cx.notify();
                        }),
                    ),
                );
        }
        let mut section = plate(&t)
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(14.))
            .child(text(theme::TITLE).child(tr("HorizonX companion")))
            .child(text(theme::CAPTION).text_color(t.muted).child(tr(
                "The separate HorizonX app keeps its own server folders. Refresh to join one of those servers or copy its Playit address.",
            )))
            .child(actions);
        if let Some(note) = self.servers.horizonx_note.clone() {
            section = section.child(notice(note, &t));
        }
        for (index, server) in self.servers.horizonx_servers.iter().cloned().enumerate() {
            let local = server.local.to_string();
            let join = button(
                SharedString::from(format!("horizonx-join-{index}")),
                "Join",
                Kind::Secondary,
                &t,
            );
            let join = if self.can_join_selected() {
                join
            } else {
                disabled(join)
            };
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(text(theme::UI).child(server.name))
                .child(
                    text(theme::CAPTION)
                        .text_color(t.muted)
                        .child(local.clone()),
                )
                .child(
                    join.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.quick_play("--server", local.clone());
                        cx.notify();
                    })),
                );
            if let Some(address) = server.playit {
                row = row.child(
                    button(
                        SharedString::from(format!("horizonx-playit-{index}")),
                        "Copy Playit address",
                        Kind::Ghost,
                        &t,
                    )
                    .on_click(move |_, _, cx| {
                        copy_to_clipboard(cx, gpui::ClipboardItem::new_string(address.clone()));
                    }),
                );
            }
            section = section.child(row);
        }
        Some(section)
    }

    fn refresh_horizonx(&mut self) {
        match horizonx::servers() {
            Ok(servers) => self.servers.horizonx_servers = servers,
            Err(error) => {
                self.servers.horizonx_servers.clear();
                self.servers.horizonx_note = Some(error);
            }
        }
    }

    fn choose_horizonx(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Open HorizonX").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                if let Some(package) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| {
                        match horizonx::launch(&package) {
                            Ok(()) => {
                                this.settings.horizonx_package = Some(package);
                                this.save_settings();
                                this.servers.horizonx_note = None;
                                this.refresh_horizonx();
                            }
                            Err(error) => this.servers.horizonx_note = Some(error),
                        }
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }
}
