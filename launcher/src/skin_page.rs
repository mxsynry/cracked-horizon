//! Settings > Account's local skin panel (`horizon_launcher::skins`): the front of the skin and
//! cape, chosen from local PNGs or a public skin profile, and the model.
#[path = "skin_catalog.rs"]
mod skin_catalog;
use super::*;
use crate::servers_page::Field;
use gpui::RenderImage;
use horizon_launcher::skins::{self, Model, Provider};
use std::path::PathBuf;
use std::sync::Arc;

/// A baked preview, or None without one.
type Preview = Option<Arc<RenderImage>>;

#[derive(Default)]
pub(super) struct SkinPanel {
    /// The offline name it is for.
    pub(super) name: String,
    /// The two previews, baked at the window's scale (skin, cape), or None without one.
    seen: Option<(f32, Preview, Preview)>,
    /// What the last choice did, or why not.
    note: Option<Result<String, String>>,
    browser: skin_catalog::Browser,
    provider: Provider,
    lookup: Option<u64>,
}

/// Points per skin texel in the preview.
const TEXEL: f32 = 6.;

impl Launcher {
    pub(super) fn open_skin(&mut self, name: String) {
        self.skin = match self.skin.take() {
            Some(p) if p.name == name => None,
            _ => {
                self.servers.text(Field::SkinUsername).set(name.clone());
                Some(SkinPanel {
                    name,
                    browser: skin_catalog::Browser::load(),
                    ..SkinPanel::default()
                })
            }
        };
    }

    fn save_look(&mut self, change: impl FnOnce(&mut skins::Look)) -> Result<(), String> {
        let Some(name) = self.skin.as_ref().map(|p| p.name.clone()) else {
            return Ok(());
        };
        let mut accounts = Accounts::load();
        // The name may have been forgotten while a file dialog was open: keep nothing for it.
        if !can_edit_look(&accounts, &name) {
            return Ok(());
        }
        let mut look = accounts.look(&name);
        change(&mut look);
        accounts.looks.insert(name.to_ascii_lowercase(), look);
        accounts.save()?;
        self.accounts = accounts;
        if let Some(p) = &mut self.skin {
            p.seen = None;
            p.lookup = None;
        }
        self.profile_heads.invalidate(&name);
        self.load_profile_heads();
        self.refresh_local_appearance(&name);
        Ok(())
    }

    fn choose_look_file(&mut self, cape: bool, cx: &mut Context<Self>) {
        let Some(name) = self.skin.as_ref().map(|panel| panel.name.clone()) else {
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
                if this.skin.as_ref().is_some_and(|panel| panel.name == name) {
                    this.take_look_file(path, cape);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn take_look_file(&mut self, path: PathBuf, cape: bool) {
        let Some(name) = self.skin.as_ref().map(|p| p.name.clone()) else {
            return;
        };
        // The name may have been forgotten while the file dialog was open.
        if !can_edit_look(&Accounts::load(), &name) {
            return;
        }
        let done = skins::keep(&skins::dir(), &name, &path, cape).and_then(|()| {
            self.save_look(|l| match cape {
                false => l.skin = true,
                true => l.cape = true,
            })?;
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
        let name = panel.name.clone();
        let provider = panel.provider;
        let lookup = LOOKUPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let username = self.servers.value(Field::SkinUsername).trim().to_owned();
        let username = if username.is_empty() {
            name.clone()
        } else {
            username
        };
        let source = username.clone();
        panel.lookup = Some(lookup);
        panel.note = None;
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
                    let accounts = Accounts::load();
                    if !can_edit_look(&accounts, &name) {
                        return Err(tr("This offline player is no longer here.").into());
                    }
                    let look =
                        skins::keep_remote(&skins::dir(), &name, &remote, &accounts.look(&name))?;
                    this.save_look(|saved| *saved = look)?;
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
        let look = self.accounts.look(&panel.name);
        let (skin_file, cape_file) = skins::files(&skins::dir(), &panel.name);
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
        let name = self.skin.as_ref()?.name.clone();
        if !can_edit_look(&self.accounts, &name) {
            self.skin = None;
            return None;
        }
        let look = self.accounts.look(&name);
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
                    let _ = this.save_look(|l| l.model = m);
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
                    let _ = this.save_look(|l| match cape {
                        false => l.skin = false,
                        true => l.cape = false,
                    });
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
        if look.skin || look.cape {
            let player = name.clone();
            let share = button("skin-share", "Copy look", Kind::Secondary, &t);
            cape_buttons = cape_buttons.child(share.on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    let code = horizon_launcher::local_friends::share(&this.accounts, &player);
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
            )));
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
                .children(self.skin_catalog(cx))
                .child(
                    text(theme::CAPTION)
                        .text_color(t.muted)
                        .line_height(px(16.))
                        .child(tr(
                            "Choose a look to equip it. Imported PNGs stay in your library. Local looks appear in Horizon on this device after launch.",
                        )),
                ),
        )
    }
}

fn can_edit_look(accounts: &Accounts, name: &str) -> bool {
    accounts
        .offline
        .iter()
        .any(|kept| kept.eq_ignore_ascii_case(name))
        || accounts.selected().is_some_and(|account| {
            account.is_local_microsoft() && account.name.eq_ignore_ascii_case(name)
        })
        || accounts
            .generated_name()
            .is_some_and(|kept| kept.eq_ignore_ascii_case(name))
}
