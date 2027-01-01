//! A Java instance's part of the glass instance dialog (`glass_instance.rs`; the mockup's
//! `InstanceModal` for Vanilla and Modded): Mojang's versions to pick from, then for Modded the
//! loaders, each with its logo, as many as `loaders::Kind` knows.
use super::*;
use crate::glass_ui::{self as ui, white};
use glass_instance::{list_box, list_choice, loaders, section, tick};
use horizon_launcher::instances::{self, Instance, Plays, Unkept};
use horizon_launcher::loaders::Loader;
use horizon_launcher::minecraft_versions::Kind as VersionKind;
use horizon_theme::glass::{fill, ink, radius};
use new_instance::{JavaChoice, NewKind, VersionFilter, VersionList};
use servers_page::Field;

impl Launcher {
    /// Mojang's catalog, with filters and a progressively loaded list.
    pub(super) fn minecraft_versions(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let soft = self.look.accent_soft;
        let Some(choice) = self.instances.dialog.as_ref().map(|d| d.java.clone()) else {
            return div();
        };
        let typed = self
            .servers
            .value(Field::InstanceVersion)
            .trim()
            .to_string();
        let search = typed.to_lowercase();
        let chosen = self.draft_minecraft();
        let filter = |id: &'static str, label: &'static str, on: bool| {
            keyboard(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px(px(12.))
                    .rounded(px(radius::CONTROL))
                    .cursor_pointer()
                    .font_family(horizon_theme::glass::FONT)
                    .text_size(px(13.))
                    .when(on, |d| {
                        d.bg(white(fill::BUTTON_HOVER))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(white(ink::FULL))
                    })
                    .when(!on, |d| {
                        d.text_color(white(ink::MUTED))
                            .hover(|s| s.text_color(white(ink::FULL)))
                    })
                    .child(tr(label)),
                &t,
            )
        };
        let filters = div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(VersionFilter::CHOICES.map(|(kind, id, label)| {
                filter(id, label, choice.version_filter == kind).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.change(|j| j.filter_versions(kind));
                        cx.notify();
                    },
                ))
            }));
        let field = div()
            .relative()
            .mb(px(10.))
            .child(
                self.field(Field::InstanceVersion, tr("Search versions"), 600., cx)
                    .w_full()
                    .pl(px(44.)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(16.))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(ui::icon("search-01", 17., white(ink::DIM))),
            );
        let line = |s: String, a: f32| {
            ui::text(14., FontWeight::NORMAL, a)
                .px(px(16.))
                .py(px(24.))
                .child(s)
        };
        let list = match &self.instances.versions {
            VersionList::NotAsked | VersionList::Loading => list_box("mc-versions", 208.).child(
                line(tr("Asking Mojang for its versions…").into(), ink::QUIET),
            ),
            VersionList::Failed(e) => list_box("mc-versions", 208.).child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(line(e.clone(), ink::FULL).text_color(ui::danger()))
                    .child(
                        button("mc-catalog-retry", "Retry", Kind::Secondary, &t).on_click(
                            cx.listener(|this, _, _, cx| this.retry_minecraft_catalog(cx)),
                        ),
                    ),
            ),
            VersionList::Ready(versions) => {
                let mut eligible = choice.visible_versions(versions, &search);
                let rows: Vec<_> = eligible
                    .by_ref()
                    .take(choice.version_rows)
                    .map(|v| {
                        let on = chosen.as_deref() == Some(v.id.as_str());
                        let id = v.id.clone();
                        let kind = match v.kind {
                            VersionKind::Release => "Release",
                            VersionKind::Snapshot => "Snapshot",
                            VersionKind::OldBeta => "Beta",
                            VersionKind::OldAlpha => "Alpha",
                        };
                        list_choice(format!("mc-{}", v.id), on, &t)
                            .py(px(10.))
                            .child(
                                ui::text(15., FontWeight::SEMIBOLD, ink::FULL)
                                    .w(px(160.))
                                    .flex_none()
                                    .truncate()
                                    .child(v.id.clone()),
                            )
                            .child(
                                ui::text(13., FontWeight::NORMAL, ink::QUIET)
                                    .flex_1()
                                    .child(format!(
                                        "{} · {}",
                                        tr(kind),
                                        v.released.get(..10).unwrap_or("")
                                    )),
                            )
                            .child(tick(on, soft))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.change(|j| j.version = Some(id.clone()));
                                cx.notify();
                            }))
                    })
                    .collect();
                if rows.is_empty() {
                    list_box("mc-versions", 208.).child(line(
                        trf("No version matches “{search}”.", &[("search", &typed)]),
                        ink::QUIET,
                    ))
                } else {
                    list_box("mc-versions", 208.).children(rows).when(
                        eligible.next().is_some(),
                        |list| {
                            list.child(filter("mc-more", "Show more versions", false).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.change(JavaChoice::more_versions);
                                    cx.notify();
                                }),
                            ))
                        },
                    )
                }
            }
        };
        section(
            tr("Minecraft version").into(),
            Some(filters),
            div().flex().flex_col().child(field).child(list),
        )
    }

    /// The loader and its exact build for the selected Minecraft version.
    pub(super) fn loader_choice(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let minecraft = self.draft_minecraft();
        if let Some(version) = &minecraft {
            self.ask_loader_versions(version, cx);
        }
        let Some(draft) = self
            .instances
            .dialog
            .as_ref()
            .map(|dialog| dialog.java.clone())
        else {
            return div();
        };
        let options: Vec<_> = loaders()
            .into_iter()
            .map(|kind| (kind, kind.name()))
            .collect();
        let weak = cx.entity().downgrade();
        let kinds = segments(
            "loader-kind",
            &options,
            draft.loader,
            &t,
            move |kind, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.change(|j| j.loader = kind);
                    cx.notify();
                });
            },
        );
        let mut body = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.))
            .child(kinds);
        if minecraft.is_some() {
            body = body
                .child(ui::text(13., FontWeight::MEDIUM, ink::SOFT).child(tr("Loader version")))
                .child(div().w_full().child(self.loader_version_list(&draft, cx)));
        }
        section(tr("Loader").into(), None, body)
    }

    /// The game and loader selection. Save resolves an automatic loader version.
    pub(super) fn draft_plays(&self) -> Option<Plays> {
        let d = self.instances.dialog.as_ref()?;
        if d.java.kind == NewKind::Horizon {
            return Some(Plays::Horizon);
        }
        let minecraft = self.draft_minecraft()?;
        let loader = (d.java.kind == NewKind::Modded).then(|| Loader {
            kind: d.java.loader,
            version: d.java.loader_version.clone().unwrap_or_default(),
        });
        Some(Plays::Java { minecraft, loader })
    }

    /// Before Save switches what `editing` plays: what can't keep working. Nothing in its folder
    /// is deleted or changed.
    pub(super) fn switch_notice(&self, editing: &Instance) -> Option<Div> {
        let to = self.draft_plays()?;
        if to == Plays::of(editing) {
            return None;
        }
        let horizon = backend::game_version(&self.draft_horizon().unwrap_or_default());
        let lines: Vec<String> = instances::unkept(editing, &to, &horizon)
            .into_iter()
            .map(|u| match u {
                Unkept::Mods { made_for, .. } => trf(
                    "Its mods made for {loader} stay in its folder but won't load.",
                    &[("loader", &made_for)],
                ),
                Unkept::ModsVersion { from, to, .. } => trf(
                    "Its mods made for Minecraft {from} stay in its folder; some may not load in {to}.",
                    &[("from", &from), ("to", &to)],
                ),
                Unkept::Worlds { from, to, .. } => trf(
                    "Its worlds were saved by Minecraft {from}: {to} upgrades them for good, and can't open them if it is older.",
                    &[("from", &from), ("to", &to)],
                ),
            })
            .collect();
        if lines.is_empty() {
            return None;
        }
        let warn = ui::color(horizon_theme::glass::WARN);
        Some(
            div()
                .flex()
                .flex_none()
                .gap(px(12.))
                .p(px(16.))
                .rounded(px(radius::POPOVER))
                .bg(warn.opacity(0.1))
                .child(ui::icon("information-circle", 20., warn))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .min_w_0()
                        .child(
                            ui::text(15., FontWeight::SEMIBOLD, ink::FULL)
                                .child(tr("What this change can't keep")),
                        )
                        .children(lines.into_iter().map(|l| {
                            ui::text(13., FontWeight::NORMAL, ink::BODY)
                                .line_height(px(19.))
                                .child(l)
                        }))
                        .child(
                            ui::text(13., FontWeight::NORMAL, ink::QUIET)
                                .line_height(px(19.))
                                .child(tr(
                                    "Save changes switches it. Nothing in its folder is deleted.",
                                )),
                        ),
                ),
        )
    }
}
