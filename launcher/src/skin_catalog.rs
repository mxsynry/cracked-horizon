//! Skin and cape browser shared by Account and Wardrobe.
use super::*;
use skins::catalog::{self, Entry};

const PAGE_SIZE: usize = 6;

#[derive(Default)]
pub(super) struct Browser {
    entries: Vec<Entry>,
    cape: bool,
    page: usize,
    thumbnails: HashMap<usize, Preview>,
    scale: f32,
}

impl Browser {
    pub(super) fn load() -> Self {
        Self {
            entries: catalog::entries(&skins::dir()),
            ..Self::default()
        }
    }
}

impl Launcher {
    pub(super) fn archive_look(
        &mut self,
        label: &str,
        skin: bool,
        cape: bool,
    ) -> Result<(), String> {
        let Some(panel) = self.skin.as_mut() else {
            return Ok(());
        };
        for is_cape in [false, true] {
            if (is_cape && cape) || (!is_cape && skin) {
                catalog::remember(
                    &skins::dir(),
                    &panel.name,
                    label,
                    &self.accounts.look(&panel.name),
                    is_cape,
                )
                .map_err(|e| {
                    trf(
                        "Equipped, but could not save a library copy. {error}",
                        &[("error", &e)],
                    )
                })?;
            }
        }
        panel.browser = Browser::load();
        panel.browser.cape = !skin && cape;
        Ok(())
    }

    fn wear_entry(&mut self, entry: &Entry) {
        let Some(name) = self.skin.as_ref().map(|p| p.name.clone()) else {
            return;
        };
        let accounts = Accounts::load();
        if !can_edit_look(&accounts, &name) {
            return;
        }
        let result = entry
            .equip(&skins::dir(), &name, &accounts.look(&name))
            .and_then(|look| self.save_look(|l| *l = look))
            .map(|()| {
                trf(
                    "Equipped {item} for {name}.",
                    &[("item", &entry.title), ("name", &name)],
                )
            });
        if let Some(panel) = self.skin.as_mut() {
            panel.note = Some(result);
        }
    }

    pub(super) fn skin_catalog(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let scale = self.scale;
        let browser = &mut self.skin.as_mut()?.browser;
        if browser.scale != scale {
            browser.thumbnails.clear();
            browser.scale = scale;
        }
        let weak = cx.entity().downgrade();
        let tabs = segments(
            "catalog-kind",
            &[(false, "Skins"), (true, "Capes")],
            browser.cape,
            &t,
            move |cape, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(panel) = this.skin.as_mut() {
                        panel.browser.cape = cape;
                        panel.browser.page = 0;
                    }
                    cx.notify();
                });
            },
        );
        let matching: Vec<_> = browser
            .entries
            .iter()
            .enumerate()
            .filter(|(_, item)| item.cape == browser.cape)
            .collect();
        let pages = matching.len().div_ceil(PAGE_SIZE).max(1);
        browser.page = browser.page.min(pages - 1);
        let page = browser.page;
        let turn = |id: &'static str, label: &'static str, next: usize, cx: &mut Context<Self>| {
            button(id, label, Kind::Ghost, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if let Some(panel) = this.skin.as_mut() {
                        panel.browser.page = next;
                    }
                    cx.notify();
                },
            ))
        };
        let nav = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .items_center()
            .child(tabs)
            .child(turn(
                "catalog-prev",
                "Previous",
                (page + pages - 1) % pages,
                cx,
            ))
            .child(
                text(theme::CAPTION)
                    .text_color(t.muted)
                    .child(format!("{} / {pages}", page + 1)),
            )
            .child(turn("catalog-next", "Next", (page + 1) % pages, cx))
            .child(
                button("catalog-files", "Saved PNGs", Kind::Ghost, &t).on_click(|_, _, cx| {
                    let dir = skins::dir().join("library");
                    if std::fs::create_dir_all(&dir).is_ok() {
                        cx.open_with_system(&dir);
                    }
                }),
            );
        let mut grid = div().flex().flex_wrap().gap(px(8.));
        for (index, entry) in matching.into_iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
            let (w, h, texel) = if entry.cape {
                (10, 16, 5.)
            } else {
                (16, 32, 3.)
            };
            let image = browser
                .thumbnails
                .entry(index)
                .or_insert_with(|| {
                    entry
                        .preview()
                        .ok()
                        .map(|pixels| art::bake(&pixels, w, h, texel, scale))
                })
                .clone();
            let selected = entry.clone();
            let tile = keyboard(div().id(("look", index)), &t)
                .w(px(120.))
                .py(px(10.))
                .gap(px(6.))
                .flex()
                .flex_col()
                .items_center()
                .rounded(px(theme::RADIUS))
                .cursor_pointer()
                .bg(t.well)
                .hover(move |s| s.bg(t.plate_soft))
                .child(
                    div()
                        .h(px(96.))
                        .flex()
                        .items_center()
                        .children(image.map(|png| {
                            gpui::img(png)
                                .w(px(w as f32 * texel))
                                .h(px(h as f32 * texel))
                        })),
                )
                .child(
                    text(theme::CAPTION)
                        .text_color(t.ink)
                        .child(entry.title.clone()),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.wear_entry(&selected);
                    cx.notify();
                }));
            grid = grid.child(tile);
        }
        Some(div().flex().flex_col().gap(px(8.)).child(nav).child(grid))
    }
}
