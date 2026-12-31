use super::*;

pub(super) const DESTINATIONS: [(Page, &str, &str, &str); 4] = [
    (Page::Play, "Play", "home", "play"),
    (Page::Mods, "Library", "package", "package-01"),
    (Page::Servers, "Servers", "server", "computer-terminal-01"),
    (Page::Appearance, "Appearance", "user", "user"),
];

impl Page {
    pub(super) fn workspace(self) -> Self {
        match self {
            Page::Versions => Page::Mods,
            Page::Wardrobe | Page::Shop => Page::Appearance,
            page => page,
        }
    }
}

impl Launcher {
    pub(super) fn workspace_tabs(&self, page: Page, cx: &mut Context<Self>) -> Option<Div> {
        let options: &[(Page, &str)] = match page.workspace() {
            Page::Mods => &[
                (Page::Mods, "Mods & packs"),
                (Page::Versions, "Horizon builds"),
            ],
            Page::Appearance if self.wardrobe_shown() => &[
                (Page::Appearance, "Skins and capes"),
                (Page::Wardrobe, "Wardrobe"),
                (Page::Shop, "Shop"),
            ],
            _ => return None,
        };
        let weak = cx.entity().downgrade();
        Some(div().flex().pt(px(18.)).pb(px(4.)).child(segments(
            "workspace-tabs",
            options,
            page,
            &self.theme,
            move |page, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.go(page);
                    cx.notify();
                });
            },
        )))
    }
}
