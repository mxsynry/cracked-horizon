use super::*;
use horizon_launcher::local_friends::{self, Change};

impl Launcher {
    pub(super) fn save_friend(&mut self) {
        let name = self.servers.value(Field::FriendName).to_string();
        let address = self.servers.value(Field::FriendAddress).to_string();
        if self.update_friends(Change::Save(&name, &address)) {
            self.servers.text(Field::FriendName).set(String::new());
            self.servers.text(Field::FriendAddress).set(String::new());
        }
    }

    fn update_friends(&mut self, change: Change<'_>) -> bool {
        match local_friends::change(&local_friends::file(), change) {
            Ok(list) => {
                self.servers.friends = list;
                self.servers.friend_error = None;
                self.load_profile_heads();
                true
            }
            Err(e) => {
                self.servers.friend_error = Some(e);
                false
            }
        }
    }

    pub(crate) fn friends_panel(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let count = self.servers.friends.len();
        let title = trf("Local friends ({count})", &[("count", &count.to_string())]);
        let hint = tr("Save a name or add a server to join. Paste a friend's look code to see their skin and cape on offline servers. Names are unverified.");
        let mut panel = plate(&t)
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .child(text(theme::TITLE).child(title))
            .child(text(theme::CAPTION).text_color(t.muted).child(hint));
        let name = self.field(Field::FriendName, tr("Player name"), 160., cx);
        let address = self.field(
            Field::FriendAddress,
            tr("Server address (optional)"),
            224.,
            cx,
        );
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(6.))
                .child(name)
                .child(address)
                .child(
                    button("save-friend", "Save friend", Kind::Secondary, &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.save_friend();
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    button("friend-paste", "Paste look", Kind::Ghost, &t).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            let code = cx
                                .read_from_clipboard()
                                .and_then(|c| c.text())
                                .unwrap_or_default();
                            this.update_friends(Change::Paste(&code));
                            cx.notify();
                        },
                    )),
                ),
        );
        if let Some(error) = &self.servers.friend_error {
            panel = panel.child(
                text(theme::CAPTION)
                    .text_color(t.danger)
                    .child(error.clone()),
            );
        }
        let hosting = self.page == Page::Servers
            && self.servers.open.as_ref().is_some_and(|d| {
                self.servers
                    .list
                    .iter()
                    .any(|e| &e.dir == d && e.host.is_none())
            });
        for i in 0..count {
            let friend = &self.servers.friends[i];
            let name = friend.name.clone();
            let address = friend.address.clone();
            let look = friend.look.is_some();
            let key = self
                .accounts
                .find(&name)
                .map(|a| self.player_head_key(&account::Player::Microsoft(a.uuid.clone()), &a.name))
                .unwrap_or_else(|| crate::profile_heads::offline_key(&name));
            let mut row = div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(8.))
                .child(self.head(&key, 30.))
                .child(text(theme::UI).child(name.clone()))
                .child(
                    text(theme::CAPTION)
                        .text_color(t.muted)
                        .child(address.clone()),
                );
            if !address.is_empty() {
                let join = address.clone();
                let button = button(format!("friend-join-{i}"), "Join", Kind::Secondary, &t);
                row = row.child(if self.can_join_selected() {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.quick_play("--server", join.clone());
                        cx.notify();
                    }))
                } else {
                    disabled(button)
                });
            }
            if hosting && self.servers.busy.is_none() {
                let allow = name.clone();
                row = row.child(
                    button(
                        format!("friend-allow-{i}"),
                        "Add to allowlist",
                        Kind::Secondary,
                        &t,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.servers.text(Field::AddPlayer).set(allow.clone());
                            this.add_player();
                            cx.notify();
                        },
                    )),
                );
            }
            let edit = name.clone();
            row = row.child(
                button(format!("friend-edit-{i}"), "Edit server", Kind::Ghost, &t).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.servers.text(Field::FriendName).set(edit.clone());
                        this.servers.text(Field::FriendAddress).set(address.clone());
                        this.servers.focus_soon = Some(Field::FriendAddress);
                        cx.notify();
                    }),
                ),
            );
            if look {
                let clear = name.clone();
                row = row.child(
                    button(format!("friend-clear-{i}"), "Clear look", Kind::Ghost, &t).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.update_friends(Change::ClearLook(&clear));
                            cx.notify();
                        }),
                    ),
                );
            }
            panel = panel.child(row.child(
                button(format!("friend-remove-{i}"), "Remove", Kind::Ghost, &t).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.update_friends(Change::Remove(&name));
                        cx.notify();
                    }),
                ),
            ));
        }
        panel
    }
}
