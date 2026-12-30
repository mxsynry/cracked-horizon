//! Settings > Accounts appearance editor for local looks and signed-in Minecraft profiles.
#[path = "skin_profile.rs"]
mod profile;
#[path = "skin_catalog.rs"]
mod skin_catalog;
use super::*;
use crate::servers_page::Field;
use gpui::RenderImage;
use horizon_launcher::skins::{self, Model, Provider};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A baked preview, or None without one.
type Preview = Option<Arc<RenderImage>>;

#[derive(Default)]
pub(super) struct SkinPanel {
    /// An offline name or a signed-in account's UUID.
    pub(super) key: String,
    /// The two previews, baked at the window's scale (skin, cape), or None without one.
    seen: Option<(f32, Preview, Preview)>,
    /// What the last choice did, or why not.
    note: Option<Result<String, String>>,
    browser: skin_catalog::Browser,
    provider: Provider,
    lookup: Option<u64>,
    profile: profile::Editor,
}

/// Points per skin texel in the preview.
const TEXEL: f32 = 6.;

impl Launcher {
    pub(super) fn open_skin(&mut self, name: String) {
        self.open_look(name.clone(), name);
    }

    pub(super) fn open_account_appearance(&mut self, uuid: &str) {
        if let Some(account) = self
            .accounts
            .accounts
            .iter()
            .find(|account| account.uuid == uuid)
        {
            self.open_look(account.uuid.clone(), account.name.clone());
        }
    }

    fn open_look(&mut self, key: String, name: String) {
        self.skin = match self.skin.take() {
            Some(p) if p.key == key => None,
            _ => {
                self.servers.text(Field::SkinUsername).set(name);
                Some(SkinPanel {
                    key,
                    browser: skin_catalog::Browser::load(),
                    ..SkinPanel::default()
                })
            }
        };
    }

    fn appearance_name(&self, key: &str) -> String {
        self.accounts
            .accounts
            .iter()
            .find(|account| account.uuid == key)
            .map_or_else(|| key.to_owned(), |account| account.name.clone())
    }

    fn save_look(&mut self, change: impl FnOnce(&mut skins::Look)) -> Result<(), String> {
        self.edit_look(|_, _, mut look| {
            change(&mut look);
            Ok(look)
        })
    }

    fn edit_look(
        &mut self,
        change: impl FnOnce(&Path, &str, skins::Look) -> Result<skins::Look, String>,
    ) -> Result<(), String> {
        let key = self
            .skin
            .as_ref()
            .map(|panel| panel.key.clone())
            .ok_or("Open a player's appearance first.")?;
        self.accounts = Accounts::edit_look(&key, |dir, look| change(dir, &key, look))?;
        if let Some(p) = &mut self.skin {
            p.seen = None;
            p.lookup = None;
        }
        self.profile_heads.invalidate(&key);
        self.load_profile_heads();
        self.refresh_local_appearance(&self.appearance_name(&key));
        Ok(())
    }

    fn choose_look_file(&mut self, cape: bool, cx: &mut Context<Self>) {
        let Some(key) = self.skin.as_ref().map(|panel| panel.key.clone()) else {
            return;
        };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.skin.as_ref().is_some_and(|panel| panel.key == key) {
                    this.take_look_file(path, cape);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn take_look_file(&mut self, path: PathBuf, cape: bool) {
        let Some(key) = self.skin.as_ref().map(|p| p.key.clone()) else {
            return;
        };
        let name = self.appearance_name(&key);
        let done = self
            .edit_look(|dir, key, mut look| {
                skins::keep(dir, key, &path, cape)?;
                if cape {
                    look.cape = true;
                } else {
                    look.skin = true;
                }
                Ok(look)
            })
            .and_then(|()| {
                self.archive_look(
                    path.file_stem().and_then(|s| s.to_str()).unwrap_or(&name),
                    !cape,
                    cape,
                )
            });
        if let Some(p) = &mut self.skin {
            let said = match cape {
                false => trf("{name}'s skin is kept.", &[("name", &name)]),
                true => trf("{name}'s cape is kept.", &[("name", &name)]),
            };
            p.note = Some(done.map(|()| said));
        }
    }

    /// Fetches an optional look off the UI thread; a deleted player never receives the result.
    pub(super) fn find_skin(&mut self, cx: &mut Context<Self>) {
        static LOOKUPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(panel) = self.skin.as_mut().filter(|panel| panel.lookup.is_none()) else {
            return;
        };
        let key = panel.key.clone();
        let provider = panel.provider;
        let lookup = LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let username = self.servers.value(Field::SkinUsername).trim().to_owned();
        panel.lookup = Some(lookup);
        panel.note = None;
        let name = self.appearance_name(&key);
        let username = if username.is_empty() {
            name.clone()
        } else {
            username
        };
        let source = username.clone();
        let task = cx
            .background_executor()
            .spawn(async move { skins::fetch(provider, &username) });
        cx.spawn(async move |this, cx| {
            let fetched = task.await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .skin
                    .as_ref()
                    .is_none_or(|panel| panel.lookup != Some(lookup))
                {
                    return;
                }
                let done = fetched.and_then(|remote| {
                    this.edit_look(|dir, key, look| skins::keep_remote(dir, key, &remote, &look))?;
                    this.archive_look(&source, remote.has_skin(), remote.has_cape())?;
                    Ok(trf(
                        "Imported a {provider} look for {name}.",
                        &[("provider", provider.name()), ("name", &name)],
                    ))
                });
                if let Some(panel) = &mut this.skin {
                    panel.lookup = None;
                    panel.note = Some(done);
                    panel.seen = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn previews(&mut self) -> (Preview, Preview) {
        let scale = self.scale;
        let Some(panel) = &mut self.skin else {
            return (None, None);
        };
        if let Some((s, skin, cape)) = &panel.seen {
            if *s == scale {
                return (skin.clone(), cape.clone());
            }
        }
        let key = self.accounts.resolved_look_key(&panel.key);
        let look = self.accounts.look(key);
        let (skin_file, cape_file) = skins::files(&skins::dir(), key);
        let read = |f: &PathBuf| std::fs::read(f).ok();
        let skin = read(&skin_file)
            .filter(|_| look.skin)
            .and_then(|b| skins::read_skin(&b).ok())
            .map(|png| art::bake(&skins::front(&png, look.model), 16, 32, TEXEL, scale));
        let cape = read(&cape_file)
            .filter(|_| look.cape)
            .and_then(|b| skins::read_cape(&b).ok())
            .map(|png| art::bake(&skins::cape_front(&png), 10, 16, TEXEL, scale));
        panel.seen = Some((scale, skin.clone(), cape.clone()));
        (skin, cape)
    }

    /// The panel, under the offline names while open.
    pub(super) fn skin_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let key = self.skin.as_ref()?.key.clone();
        if !self.accounts.can_edit_look(&key) {
            self.skin = None;
            return None;
        }
        let name = self.appearance_name(&key);
        let look = self.accounts.look(self.accounts.resolved_look_key(&key));
        let (skin, cape) = self.previews();
        let frame = |w: f32, h: f32, image: Preview, empty: &'static str| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(w + 24.))
                .h(px(h + 24.))
                .bg(t.well)
                .border_2()
                .border_color(t.outline)
                .child(match image {
                    Some(i) => gpui::img(i).w(px(w)).h(px(h)).into_any_element(),
                    None => text(theme::CAPTION)
                        .text_color(t.muted)
                        .child(tr(empty))
                        .into_any_element(),
                })
        };
        let weak = cx.entity().downgrade();
        let model = segments(
            "skin-model",
            &[(Model::Classic, "Classic arms"), (Model::Slim, "Slim arms")],
            look.model,
            &t,
            move |m, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Err(error) = this.save_look(|l| l.model = m) {
                        if let Some(panel) = &mut this.skin {
                            panel.note = Some(Err(error));
                        }
                    }
                    cx.notify();
                });
            },
        );
        let pick = |id: &'static str, label: &'static str, cape: bool, cx: &mut Context<Self>| {
            button(id, label, Kind::Secondary, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.choose_look_file(cape, cx);
                    cx.notify();
                },
            ))
        };
        let drop = |id: &'static str, label: &'static str, cape: bool, cx: &mut Context<Self>| {
            button(id, label, Kind::Ghost, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if let Err(error) = this.save_look(|l| match cape {
                        false => l.skin = false,
                        true => l.cape = false,
                    }) {
                        if let Some(panel) = &mut this.skin {
                            panel.note = Some(Err(error));
                        }
                    }
                    cx.notify();
                },
            ))
        };
        let mut skin_buttons = div().flex().flex_wrap().gap(px(6.)).child(pick(
            "skin-choose",
            "Choose a skin…",
            false,
            cx,
        ));
        if look.skin {
            skin_buttons = skin_buttons.child(drop("skin-remove", "Default skin", false, cx));
        }
        let provider = self.skin.as_ref()?.provider;
        let busy = self.skin.as_ref().is_some_and(|p| p.lookup.is_some());
        let weak = cx.entity().downgrade();
        let providers = segments(
            "skin-provider",
            &[
                (Provider::Ely, "Ely.by"),
                (Provider::Minecraft, "Minecraft"),
                (Provider::Laby, Provider::Laby.name()),
                (Provider::TLauncher, "TLauncher"),
            ],
            provider,
            &t,
            move |provider, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(panel) = this.skin.as_mut().filter(|p| p.lookup.is_none()) {
                        panel.provider = provider;
                        panel.note = None;
                    }
                    cx.notify();
                });
            },
        );
        let find = button(
            "skin-find",
            if busy {
                "Looking up…"
            } else {
                match provider {
                    Provider::Ely => "Find on Ely.by",
                    Provider::Minecraft => "Find on Minecraft",
                    Provider::Laby => "Find on Laby.net",
                    Provider::TLauncher => "Find on TLauncher",
                }
            },
            Kind::Secondary,
            &t,
        );
        let find = if busy {
            disabled(find)
        } else {
            find.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.find_skin(cx);
                cx.notify();
            }))
        };
        let username = self.field(Field::SkinUsername, tr("Skin username"), 170., cx);
        let manage = |id, label, url: &'static str| {
            button(id, label, Kind::Ghost, &t).on_click(move |_, _, cx| cx.open_url(url))
        };
        skin_buttons = skin_buttons
            .child(manage(
                "skin-manage-ely",
                "Customize on Ely.by",
                horizon_addresses::ELY_SKIN_EDITOR,
            ))
            .child(manage(
                "skin-manage-sk",
                "SKlauncher skins",
                horizon_addresses::SKLAUNCHER_SKINS,
            ));
        let mut cape_buttons = div().flex().flex_wrap().gap(px(6.)).child(pick(
            "cape-choose",
            "Choose a cape…",
            true,
            cx,
        ));
        if look.cape {
            cape_buttons = cape_buttons.child(drop("cape-remove", "No cape", true, cx));
        }
        cape_buttons = cape_buttons.child(
            button("look-import", "Import look…", Kind::Ghost, &t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import_look(cx))),
        );
        if look.skin || look.cape {
            let player = name.clone();
            let key = key.clone();
            let share = button("skin-share", "Copy look", Kind::Secondary, &t);
            cape_buttons = cape_buttons.child(share.on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    let code = horizon_launcher::local_friends::share_profile(&this.accounts, &player, &key);
                    let result = code.map(|code| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                        #[cfg(target_os = "linux")]
                        sync_system_clipboard(code);
                        tr("Copied your name, skin and cape. Your friend can use Paste look under Local friends.").to_string()
                    });
                    if let Some(panel) = this.skin.as_mut() {
                        panel.note = Some(result);
                    }
                    cx.notify();
                },
            ))).child(button("look-export", "Export look…", Kind::Ghost, &t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.export_look(cx))));
        }
        let note = self.skin.as_ref().and_then(|p| p.note.clone());
        Some(
            plate(&t)
                .flex()
                .flex_col()
                .gap(px(12.))
                .px(px(16.))
                .py(px(12.))
                .when(!t.glass, |d| d.ml(px(40.)))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(16.))
                        .child(frame(16. * TEXEL, 32. * TEXEL, skin, "Default"))
                        .child(frame(10. * TEXEL, 16. * TEXEL, cape, "No cape"))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_start()
                                .flex_1()
                                .min_w_0()
                                .gap(px(10.))
                                .child(
                                    caps(trf("{name}'s skin", &[("name", &name)]))
                                        .text_color(t.muted),
                                )
                                .child(providers)
                                .child(div().flex().flex_wrap().items_center().gap(px(6.)).child(username).child(find))
                                .child(skin_buttons)
                                .child(model)
                                .child(cape_buttons)
                                .children(note.map(|n| match n {
                                    Ok(said) => {
                                        text(theme::CAPTION).text_color(t.muted).child(said)
                                    }
                                    Err(e) => text(theme::CAPTION).text_color(t.danger).child(e),
                                })),
                        ),
                )
                .children(self.minecraft_profile_panel(cx))
                .children(self.skin_catalog(cx))
                .child(
                    text(theme::CAPTION)
                        .text_color(t.muted)
                        .line_height(px(16.))
                        .child(tr(
                            "Local looks appear in Horizon on this device. Export a look to share its skin, cape and model.",
                        )),
                ),
        )
    }

    fn import_look(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.skin.as_ref().map(|panel| panel.key.clone()) else {
            return;
        };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import look").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.first() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if !this.skin.as_ref().is_some_and(|panel| panel.key == key) {
                    return;
                }
                let result = this
                    .edit_look(|dir, key, look| {
                        horizon_launcher::local_friends::import_profile(path, dir, key, &look)
                    })
                    .map(|()| tr("Imported the Horizon look.").to_owned());
                if let Some(panel) = &mut this.skin {
                    panel.note = Some(result);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn export_look(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = &self.skin else {
            return;
        };
        let key = panel.key.clone();
        let name = self.appearance_name(&key);
        let code = match horizon_launcher::local_friends::share_profile(&self.accounts, &name, &key)
        {
            Ok(code) => code,
            Err(error) => {
                if let Some(panel) = &mut self.skin {
                    panel.note = Some(Err(error));
                }
                cx.notify();
                return;
            }
        };
        let folder = dirs::download_dir().unwrap_or_else(backend::data_dir);
        let path = cx.prompt_for_new_path(&folder, Some(&format!("{name}.horizonlook")));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else {
                return;
            };
            let result = std::fs::write(path, code)
                .map(|()| tr("Exported the Horizon look.").into())
                .map_err(|error| error.to_string());
            let _ = this.update(cx, |this, cx| {
                if let Some(panel) = this.skin.as_mut().filter(|panel| panel.key == key) {
                    panel.note = Some(result);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
