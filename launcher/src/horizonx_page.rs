use super::*;
use horizon_launcher::horizonx;

impl Launcher {
    pub(super) fn horizonx_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        if !horizonx::SUPPORTED {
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
            .child(text(theme::TITLE).child(tr("HorizonX hosting")))
            .child(text(theme::CAPTION).text_color(t.muted).child(tr(
                "Create and manage servers in HorizonX, then join them here. HorizonX keeps its own server files.",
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
