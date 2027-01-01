//! The appearance workspace for local looks and signed-in Minecraft profiles.
#[path = "skin_profile.rs"]
mod profile;
#[path = "skin_catalog.rs"]
mod skin_catalog;
use super::*;
use crate::servers_page::Field;
use gpui::RenderImage;
use horizon_launcher::skins::{self, Model, Provider, RemoteLook};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A baked preview, or None without one.
type Preview = Option<Arc<RenderImage>>;

#[derive(Clone, Copy, Default, PartialEq)]
enum LookSource {
    #[default]
    Profile,
    Gallery,
    Saved,
}

struct FoundLook {
    provider: &'static str,
    title: String,
    look: RemoteLook,
}

#[derive(Default)]
pub(super) struct SkinPanel {
    /// An offline name or a signed-in account's UUID.
    pub(super) key: String,
    /// The two previews, baked at the window's scale (skin, cape), or None without one.
    seen: Option<(f32, Preview, Preview)>,
    /// What the last choice did, or why not.
    note: Option<Result<String, String>>,
    browser: skin_catalog::Browser,
    source: LookSource,
    provider: Provider,
    lookup: Option<u64>,
    found: Option<FoundLook>,
    profile: profile::Editor,
}

/// Points per skin texel in the preview.
const TEXEL: f32 = 5.;

impl Launcher {
    pub(super) fn open_skin(&mut self, name: String) {
        self.go(Page::Appearance);
        self.select_look(name.clone(), name);
    }

    pub(super) fn open_account_appearance(&mut self, uuid: &str) {
        if let Some((key, name)) = self
            .accounts
            .accounts
            .iter()
            .find(|account| account.uuid == uuid)
            .map(|account| (account.uuid.clone(), account.name.clone()))
        {
            self.go(Page::Appearance);
            self.select_look(key, name);
        }
    }

    fn select_look(&mut self, key: String, name: String) {
        if self.skin.as_ref().is_some_and(|panel| panel.key == key) {
            return;
        }
        self.servers.text(Field::SkinUsername).set(name);
        self.servers.text(Field::SkinGalleryLink).set(String::new());
        self.skin = Some(SkinPanel {
            key,
            browser: skin_catalog::Browser::load(),
            ..SkinPanel::default()
        });
    }

    pub(super) fn appearance_page(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        if self
            .skin
            .as_ref()
            .is_none_or(|panel| !self.accounts.can_edit_look(&panel.key))
        {
            let player = match self.accounts.player() {
                account::Player::Microsoft(id) => Some(id),
                account::Player::Offline(name) => Some(name),
                account::Player::GameName => self.accounts.generated_name(),
            };
            if let Some(key) = player {
                let name = self.appearance_name(&key);
                self.select_look(key, name);
            }
        }
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(text(theme::DISPLAY).child(tr("Appearance")))
            .child(
                button(
                    "manage-appearance-accounts",
                    "Manage accounts",
                    Kind::Ghost,
                    &t,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.open_accounts();
                    cx.notify();
                })),
            );
        let panel = self.skin_panel(cx).unwrap_or_else(|| {
            text(theme::UI)
                .text_color(t.ink_soft)
                .child(tr("Add an offline name or sign in to customize a player."))
        });
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(16.))
            .pt(px(18.))
            .child(header)
            .child(panel)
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

    pub(super) fn find_skin(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = &self.skin else {
            return;
        };
        let provider = panel.provider;
        let username = self.servers.value(Field::SkinUsername).trim();
        let username = if username.is_empty() {
            self.appearance_name(&panel.key)
        } else {
            username.to_owned()
        };
        self.preview_look(
            provider.name(),
            username.clone(),
            move || skins::fetch(provider, &username),
            cx,
        );
    }

    pub(super) fn find_gallery_look(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = &self.skin else {
            return;
        };
        let key = self.accounts.resolved_look_key(&panel.key);
        let model = self.accounts.look(key).model;
        let url = self.servers.value(Field::SkinGalleryLink).trim().to_owned();
        self.preview_look(
            "Xyrios",
            "Xyrios".into(),
            move || skins::xyrios::fetch(&url, model),
            cx,
        );
    }

    fn preview_look(
        &mut self,
        provider: &'static str,
        title: String,
        fetch: impl FnOnce() -> Result<RemoteLook, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        static LOOKUPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(panel) = self.skin.as_mut().filter(|panel| panel.lookup.is_none()) else {
            return;
        };
        let lookup = LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        panel.lookup = Some(lookup);
        panel.note = None;
        panel.found = None;
        panel.seen = None;
        let task = cx.background_executor().spawn(async move { fetch() });
        cx.spawn(async move |this, cx| {
            let fetched = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(panel) = this.skin.as_mut().filter(|p| p.lookup == Some(lookup)) else {
                    return;
                };
                panel.lookup = None;
                panel.seen = None;
                match fetched {
                    Ok(look) => {
                        panel.found = Some(FoundLook {
                            provider,
                            title,
                            look,
                        })
                    }
                    Err(error) => panel.note = Some(Err(error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_preview(&mut self) {
        let Some(card) = self.skin.as_mut() else {
            return;
        };
        let Some(found) = card.found.take() else {
            return;
        };
        let key = card.key.clone();
        let done =
            self.edit_look(|dir, key, look| skins::keep_remote(dir, key, &found.look, &look));
        let applied = done.is_ok();
        let name = self.appearance_name(&key);
        let note = done.map(|()| {
            let applied = trf(
                "Imported a {provider} look for {name}.",
                &[("provider", found.provider), ("name", &name)],
            );
            match self.archive_look(&found.title, found.look.has_skin(), found.look.has_cape()) {
                Ok(()) => applied,
                Err(error) => trf(
                    "{applied} Saved looks could not keep a copy. {error}",
                    &[("applied", &applied), ("error", &error)],
                ),
            }
        });
        if let Some(card) = &mut self.skin {
            if !applied {
                card.found = Some(found);
            }
            card.note = Some(note);
        }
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
        let preview_skin = |bytes: &[u8], model| {
            skins::read_skin(bytes)
                .ok()
                .map(|png| art::bake(&skins::front(&png, model), 16, 32, TEXEL, scale))
        };
        let preview_cape = |bytes: &[u8]| {
            skins::read_cape(bytes)
                .ok()
                .map(|png| art::bake(&skins::cape_front(&png), 10, 16, TEXEL, scale))
        };
        let found = panel.found.as_ref().map(|candidate| &candidate.look);
        let skin = found
            .and_then(RemoteLook::skin_png)
            .and_then(|(bytes, model)| preview_skin(bytes, model))
            .or_else(|| {
                read(&skin_file)
                    .filter(|_| look.skin)
                    .and_then(|b| preview_skin(&b, look.model))
            });
        let cape = found
            .and_then(RemoteLook::cape_png)
            .and_then(preview_cape)
            .or_else(|| {
                read(&cape_file)
                    .filter(|_| look.cape)
                    .and_then(|b| preview_cape(&b))
            });
        panel.seen = Some((scale, skin.clone(), cape.clone()));
        (skin, cape)
    }

    fn skin_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let panel = self.skin.as_ref()?;
        let key = panel.key.clone();
        if !self.accounts.can_edit_look(&key) {
            self.skin = None;
            return None;
        }
        let name = self.appearance_name(&key);
        let look = self.accounts.look(self.accounts.resolved_look_key(&key));
        let source = panel.source;
        let pending = panel.found.is_some();
        let note = panel.note.clone();
        let (skin, cape) = self.previews();
        let tile = |image: Preview, title: &'static str, empty: &'static str, height| {
            let body = match image {
                Some(img) => gpui::img(img)
                    .h(px(height - 16.))
                    .object_fit(gpui::ObjectFit::Contain)
                    .into_any_element(),
                None => text(theme::CAPTION)
                    .text_color(t.muted)
                    .child(tr(empty))
                    .into_any_element(),
            };
            div()
                .flex()
                .flex_1()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w_full()
                        .h(px(height))
                        .bg(t.well)
                        .rounded(px(6.))
                        .child(body),
                )
                .child(text(theme::CAPTION).text_color(t.ink_soft).child(tr(title)))
        };
        let weak = cx.entity().downgrade();
        let model = segments(
            "skin-model",
            &[(Model::Classic, "Classic arms"), (Model::Slim, "Slim arms")],
            look.model,
            &t,
            move |m, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Err(error) = this.save_look(|look| look.model = m) {
                        if let Some(panel) = &mut this.skin {
                            panel.note = Some(Err(error));
                        }
                    }
                    cx.notify();
                });
            },
        );
        let pick = |id, label, cape, cx: &mut Context<Launcher>| {
            button(id, label, Kind::Secondary, &t).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.choose_look_file(cape, cx)),
            )
        };
        let drop = |id, label, cape, cx: &mut Context<Launcher>| {
            button(id, label, Kind::Ghost, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    let result = this.save_look(|look| {
                        if cape {
                            look.cape = false;
                        } else {
                            look.skin = false;
                        }
                    });
                    if let (Err(error), Some(panel)) = (result, this.skin.as_mut()) {
                        panel.note = Some(Err(error));
                    }
                    cx.notify();
                },
            ))
        };
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .child(pick("skin-choose", "Skin PNG…", false, cx))
            .child(pick("cape-choose", "Cape PNG…", true, cx))
            .when(look.skin, |d| {
                d.child(drop("skin-remove", "Default skin", false, cx))
            })
            .when(look.cape, |d| {
                d.child(drop("cape-remove", "No cape", true, cx))
            });
        let mut share = div().flex().flex_wrap().gap(px(6.)).child(
            button("look-import", "Import look…", Kind::Ghost, &t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import_look(cx))),
        );
        if look.skin || look.cape {
            let player = name.clone();
            share = share.child(button("look-export", "Export look…", Kind::Ghost, &t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.export_look(cx))))
                .child(button("skin-share", "Copy look", Kind::Ghost, &t)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let result = horizon_launcher::local_friends::share_profile(&this.accounts, &player, &key)
                            .map(|code| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                                #[cfg(target_os = "linux")]
                                sync_system_clipboard(code);
                                tr("Copied your name, skin and cape. Your friend can use Paste look under Local friends.").into()
                            });
                        if let Some(panel) = &mut this.skin { panel.note = Some(result); }
                        cx.notify();
                    })));
        }
        let wide = self.window_width >= 1160.;
        let player = div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .bg(t.panel)
            .border_1()
            .border_color(t.rule)
            .rounded(px(8.))
            .when(wide, |d| d.w(px(280.)))
            .when(!wide, |d| d.w_full())
            .child(text(theme::TITLE).child(name))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(tile(skin, "Skin", "Default skin", 176.))
                    .child(tile(cape, "Cape", "No cape", 96.)),
            )
            .when(pending, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            button("use-look", "Apply look", Kind::Primary, &t).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.apply_preview();
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(button("discard-look", "Cancel", Kind::Ghost, &t).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                if let Some(panel) = this.skin.as_mut() {
                                    panel.found = None;
                                    panel.seen = None;
                                }
                                cx.notify();
                            }),
                        )),
                )
            })
            .when(!pending, |d| {
                d.child(div().flex().child(model))
                    .child(actions)
                    .child(share)
            });
        let weak = cx.entity().downgrade();
        let tabs = segments(
            "look-source",
            &[
                (LookSource::Profile, "Public profiles"),
                (LookSource::Gallery, "SKlauncher gallery"),
                (LookSource::Saved, "Saved looks"),
            ],
            source,
            &t,
            move |source, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(panel) = &mut this.skin {
                        panel.source = source;
                        panel.lookup = None;
                        panel.note = None;
                    }
                    cx.notify();
                });
            },
        );
        let source_body = match source {
            LookSource::Profile => self.public_look(cx),
            LookSource::Gallery => self.gallery_look(cx),
            LookSource::Saved => self.skin_catalog(cx).unwrap_or_else(div),
        };
        let workspace = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(12.))
            .child(div().flex().child(tabs))
            .child(source_body)
            .children(note.map(|message| match message {
                Ok(said) => text(theme::CAPTION).text_color(t.ink_soft).child(said),
                Err(error) => text(theme::CAPTION).text_color(t.danger).child(error),
            }))
            .children(self.minecraft_profile_panel(cx));
        Some(
            div()
                .flex()
                .gap(px(18.))
                .items_start()
                .when(!wide, |d| d.flex_col().items_stretch())
                .child(player)
                .child(workspace),
        )
    }

    fn public_look(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let Some(panel) = &self.skin else {
            return div();
        };
        let provider = panel.provider;
        let busy = panel.lookup.is_some();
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
                    if let Some(panel) = this.skin.as_mut().filter(|panel| panel.lookup.is_none()) {
                        panel.provider = provider;
                        panel.note = None;
                    }
                    cx.notify();
                });
            },
        );
        let find = button(
            "skin-find",
            if busy { "Looking up…" } else { "Preview" },
            Kind::Secondary,
            &t,
        );
        let find = if busy {
            disabled(find)
        } else {
            find.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.find_skin(cx)))
        };
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.))
            .child(providers)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(self.field(Field::SkinUsername, tr("Skin username"), 180., cx))
                    .child(find),
            )
            .when(provider == Provider::Ely, |d| {
                d.child(
                    button("skin-manage-ely", "Customize on Ely.by", Kind::Ghost, &t)
                        .on_click(|_, _, cx| cx.open_url(horizon_addresses::ELY_SKIN_EDITOR)),
                )
            })
    }

    fn gallery_look(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let busy = self
            .skin
            .as_ref()
            .is_some_and(|panel| panel.lookup.is_some());
        let preview = button(
            "gallery-preview",
            if busy { "Looking up…" } else { "Preview" },
            Kind::Secondary,
            &t,
        );
        let preview = if busy {
            disabled(preview)
        } else {
            preview.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.find_gallery_look(cx)))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                text(theme::UI)
                    .text_color(t.ink_soft)
                    .child(tr("Paste a skin or cape link from the Xyrios gallery.")),
            )
            .child(
                text(theme::CAPTION)
                    .text_color(t.ink_soft)
                    .child(tr("The import changes this Horizon profile.")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(self.field(Field::SkinGalleryLink, tr("Gallery link"), 320., cx))
                    .child(preview),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        button("browse-gallery-skins", "Browse skins", Kind::Ghost, &t)
                            .on_click(|_, _, cx| cx.open_url(horizon_addresses::XYRIOS_SKINS)),
                    )
                    .child(
                        button("browse-gallery-capes", "Browse capes", Kind::Ghost, &t)
                            .on_click(|_, _, cx| cx.open_url(horizon_addresses::XYRIOS_CAPES)),
                    )
                    .child(
                        button(
                            "skin-manage-sk",
                            "Manage SKlauncher profile",
                            Kind::Ghost,
                            &t,
                        )
                        .on_click(|_, _, cx| cx.open_url(horizon_addresses::SKLAUNCHER_SKINS)),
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
