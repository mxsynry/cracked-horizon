use super::*;
use horizon_launcher::port_forward;

#[derive(Default)]
pub(super) struct Forwarding {
    busy: bool,
    error: Option<String>,
    lease: Option<(port_forward::Lease, Instant)>,
}

impl Forwarding {
    pub(super) fn complete(&mut self, result: Result<Option<port_forward::Lease>, String>) {
        self.busy = false;
        self.error = None;
        match result {
            Ok(lease) => self.lease = lease.map(|lease| (lease, Instant::now())),
            Err(error) => self.error = Some(error),
        }
    }
}

impl Launcher {
    pub(super) fn port_controls(&mut self, port: u16, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        if self.servers.open.as_ref().is_none_or(|dir| {
            !self
                .servers
                .list
                .iter()
                .any(|entry| &entry.dir == dir && entry.host.is_none())
        }) || self.servers.config.is_none()
        {
            return div();
        }
        if !self.servers.texts.contains_key(&Field::Port) {
            self.servers.text(Field::Port).set(port.to_string());
        }
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(caps(tr("Server port")).text_color(t.muted))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .child(self.field(Field::Port, "25565", 96., cx))
                    .child(
                        button("overview-port-save", "Save", Kind::Secondary, &t).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.save_port();
                                cx.notify();
                            }),
                        ),
                    ),
            );
        let note = |label: String| text(theme::CAPTION).text_color(t.muted).child(label);
        if let Some((Field::Port, error)) = self.servers.invalid {
            panel = panel.child(text(theme::CAPTION).text_color(t.danger).child(tr(error)));
        }
        if self.servers.status().running() {
            panel = panel.child(note(
                tr("Restart the server after changing its port.").into(),
            ));
        }
        let forwarding = &self.servers.forwarding;
        if forwarding.busy {
            return panel.child(note(tr("Waiting for the router…").into()));
        }
        let current = forwarding
            .lease
            .filter(|(lease, at)| at.elapsed().as_secs() < u64::from(lease.seconds));
        let (action, target, release) = if let Some((lease, at)) = current {
            let remaining = u64::from(lease.seconds)
                .saturating_sub(at.elapsed().as_secs())
                .div_ceil(60);
            panel = panel.child(note(trf(
                "Router TCP {external} → local {local} · {minutes} min left",
                &[
                    ("external", &lease.external.to_string()),
                    ("local", &lease.local.to_string()),
                    ("minutes", &remaining.to_string()),
                ],
            )));
            ("Stop forwarding", lease.local, Some(lease))
        } else {
            panel = panel.child(note(trf("NAT-PMP requests public TCP access to port {port} for one hour. Use a whitelist. Tailscale needs no forwarding.", &[("port",&port.to_string())])));
            ("Forward TCP for 1 hour", port, None)
        };
        if let Some(error) = &forwarding.error {
            panel = panel.child(
                text(theme::CAPTION)
                    .text_color(t.danger)
                    .child(error.clone()),
            );
        }
        if release.is_none()
            && (self.servers.applying
                || self.servers.value(Field::Port).trim().parse::<u16>() != Ok(port))
        {
            return panel;
        }
        panel.child(
            button("router-forward", action, Kind::Secondary, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    if this.servers.forwarding.busy {
                        return;
                    }
                    this.servers.forwarding.busy = true;
                    let tx = this.servers.tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(Event::Forwarded(port_forward::map(target, release)));
                    });
                    cx.notify();
                },
            )),
        )
    }
}
