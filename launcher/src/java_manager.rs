//! Discover and install Java runtimes from the launcher's settings and instance editor.
use super::*;
use horizon_launcher::java::{self, Need, Runtime, Source};
use servers_page::Field;

#[derive(Default)]
pub(super) struct Manager {
    open: Option<bool>,
    busy: bool,
    runtimes: Vec<Runtime>,
    error: Option<String>,
}

impl Launcher {
    fn refresh_java_manager(&mut self, major: Option<u32>, cx: &mut Context<Self>) {
        if self.java_manager.busy {
            return;
        }
        self.java_manager.busy = true;
        self.java_manager.error = None;
        let task = cx.background_executor().spawn(async move {
            let installed = major
                .map(|major| {
                    Need::named(&major.to_string()).and_then(|need| java::install(&need, &|_| {}))
                })
                .transpose();
            let mut runtimes = java::mojang_runtimes(&java::runtimes_dir());
            for runtime in java::installed() {
                if !runtimes.iter().any(|found| found.home == runtime.home) {
                    runtimes.push(runtime);
                }
            }
            runtimes.sort_by_key(|runtime| std::cmp::Reverse(runtime.major));
            (runtimes, installed.err())
        });
        cx.spawn(async move |this, cx| {
            let (runtimes, error) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.java_manager.runtimes = runtimes;
                this.java_manager.error = error;
                this.java_manager.busy = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn java_manager(&mut self, picker: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let open = self.java_manager.open == Some(picker);
        let busy = self.java_manager.busy;
        let toggle = button(
            format!("java-manager-{picker}"),
            if open { "Close" } else { "Manage Java" },
            Kind::Secondary,
            &t,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.java_manager.open = (!open).then_some(picker);
            if !open {
                this.refresh_java_manager(None, cx);
            }
            cx.notify();
        }));
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(crate::glass_ui::setting_row(
                tr("Java runtimes"),
                Some(
                    div()
                        .child(tr(
                            "Install a Mojang runtime or use Java already on this computer.",
                        ))
                        .into_any_element(),
                ),
                Some(toggle.into_any_element()),
            ));
        if !open {
            return panel;
        }
        let downloaded = |major| {
            self.java_manager
                .runtimes
                .iter()
                .any(|runtime| runtime.major == major && runtime.source == Source::Mojang)
        };
        let downloads = java::Need::downloadable_majors().map(|major| {
            let label = trf("Install Java {major}", &[("major", &major.to_string())]);
            let button = button(format!("java-install-{major}"), label, Kind::Ghost, &t);
            if busy || downloaded(major) {
                disabled(button)
            } else {
                button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.refresh_java_manager(Some(major), cx);
                }))
            }
        });
        panel = panel.child(div().flex().flex_wrap().gap(px(6.)).children(downloads));
        if busy {
            panel = panel.child(text(theme::CAPTION).child(tr("Checking Java runtimes…")));
        }
        if let Some(error) = &self.java_manager.error {
            panel = panel.child(notice(error.clone(), &t));
        }
        if picker {
            panel = panel.child(
                button("java-auto-pick", "Select automatically", Kind::Ghost, &t).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.servers.text(Field::JavaHome).set(String::new());
                        cx.notify();
                    }),
                ),
            );
        }
        for (index, runtime) in self.java_manager.runtimes.iter().enumerate() {
            let home = runtime.home.to_string_lossy().into_owned();
            let label = format!("Java {}", runtime.version);
            let choose = picker.then(|| {
                let home = home.clone();
                button(format!("java-select-{index}"), "Use", Kind::Secondary, &t)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.servers.text(Field::JavaHome).set(home.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            });
            panel = panel.child(crate::glass_ui::setting_row(
                label,
                Some(div().child(home).into_any_element()),
                choose,
            ));
        }
        panel
    }
}
