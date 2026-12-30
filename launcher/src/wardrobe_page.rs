//! The Wardrobe page (top bar, between Servers and Versions), in the glass look. Every player can
//! open it: local profiles keep their own outfit and switches, while verified Microsoft accounts
//! also sync with the cosmetics service. The player wears its items in 3D (`viewer`: drag to turn,
//! scroll to zoom, a hovered card tries its item on), with a row per slot, what the account owns
//! for the chosen slot, the purchase history, one plain button
//! to the Shop tab ("Get more cosmetics"; `shop.rs`: browsing, prices, the
//! basket and the founder claim, paid on the website; "Claim for free" where Paddle doesn't sell:
//! `Claim::here`, decided by the service), and three switches:
//! Show my cosmetics (the account's, on the service), Hide
//! other players' cosmetics and Hide other players' trails and auras (the game's
//! `horizon-extras.txt`, `horizon_cosmetics::prefs`, also in its settings).
//!
//! It opens on the outfit kept on disk (`wardrobe::Saved`), so it shows offline and when the
//! service fails. Verified accounts queue changes for the service; offline profiles keep their
//! changes locally. The talking is `horizon_launcher::wardrobe`'s, on a background thread.
use super::*;
use crate::glass_ui as ui;
use gpui::RenderImage;
use horizon_cosmetics::prefs::{self, Others, Prefs};
use horizon_cosmetics::{Item, Slot, Texture};
use horizon_launcher::wardrobe::{
    local, Catalogue, Change, Claim, ClaimState, Error, Me, Saved, Service, Session,
};
use horizon_theme::glass::{fill, ink, radius};
use servers_page::Field;
use std::collections::HashMap;
use std::sync::Arc;

mod marks;
mod purchases;
mod shop;
mod viewer;
pub(super) use marks::Marks;
pub(super) use shop::Shop;
use viewer::{Outfit, Viewer};
/// How long a line like "Equipped Founder Visor." stays.
const TOAST: Duration = Duration::from_secs(4);

/// The slots a row each, with their names. Name tags have no model; launcher themes are free in
/// Settings, not worn.
const SLOTS: [(&str, &str); 8] = [
    ("head", "Head"),
    ("back", "Back"),
    ("torso", "Shirt"),
    ("shoulder", "Shoulder pet"),
    ("companion", "Companion"),
    ("trail", "Trail"),
    ("aura", "Aura"),
    ("name_tag", "Name tag"),
];

/// Where the service stands, as the page tells it.
#[derive(Clone, PartialEq)]
enum Status {
    Loading,
    Ready,
    /// Not reached: changes wait on disk.
    Offline,
    /// It answered with a failure; the details line to copy.
    Failed(String),
    /// Mojang didn't confirm the account, in words.
    Account(String),
}

pub(super) struct Wardrobe {
    /// The Microsoft or local player it is for.
    uuid: String,
    saved: Saved,
    /// Changes made while a background request is using an older copy of the outfit.
    deferred: Vec<Change>,
    items: HashMap<String, Arc<Item>>,
    local_items: horizon_cosmetics::Worn,
    styles: Vec<local::Style>,
    session: Option<Arc<Session>>,
    /// The skin and whether its arms are slim.
    skin: Option<(Arc<Texture>, bool)>,
    status: Status,
    busy: bool,
    slot: &'static str,
    /// The card under the pointer: its slot and item (None: "Nothing"), tried on in the view.
    hover: Option<(&'static str, Option<String>)>,
    /// The player in 3D, made on the first draw of the page.
    viewer: Option<gpui::Entity<Viewer>>,
    /// The outfit last handed to the viewer.
    shown: Option<Outfit>,
    /// The pointer turns the view (pressed in it, not let go yet).
    dragging: bool,
    toast: Option<(String, Instant)>,
}

impl Wardrobe {
    fn local_preview(&self, slot: &str) -> Option<&Arc<Item>> {
        if let Some((hovered, id)) = &self.hover {
            if *hovered == slot {
                return self
                    .styles
                    .iter()
                    .find(|s| {
                        Some(&s.item.id) == id.as_ref() && local::slot_name(s.item.slot) == slot
                    })
                    .map(|s| &s.item);
            }
        }
        self.local_items
            .iter()
            .find(|i| local::slot_name(i.slot) == slot)
    }
}

/// What a background trip to the service brings back.
struct Trip {
    uuid: String,
    saved: Saved,
    items: HashMap<String, Arc<Item>>,
    session: Option<Arc<Session>>,
    result: Result<(), Error>,
}

/// The launcher's data folder for the Wardrobe: per-account outfits, item files by hash.
fn dir() -> std::path::PathBuf {
    backend::data_dir().join("wardrobe")
}

/// An offline name has its own saved outfit and a stable player id, as it does in the game.
fn local_account(name: &str) -> account::Account {
    account::Account {
        uuid: format!("{:032x}", horizon_platform::protocol::offline_uuid(name)),
        name: name.to_owned(),
        skin: None,
        cape: None,
        local: None,
    }
}

/// A public catalogue and a local player suffice to browse and use local switches. The service
/// replaces this with the verified account's answer when one is available.
fn local_outfit(account: &account::Account, catalogue: Option<&Catalogue>, visible: bool) -> Me {
    Me {
        uuid: account.uuid.clone(),
        name: account.name.clone(),
        owned: Vec::new(),
        equipped: Default::default(),
        visible,
        claim: catalogue.map_or_else(
            || Claim {
                state: ClaimState::NotYet,
                items: Vec::new(),
                starts_at: None,
                ends_at: None,
                claimed: None,
                open: false,
                preview: false,
                one_click: false,
            },
            |c| c.claim.clone(),
        ),
        purchases: Vec::new(),
    }
}

/// The game language whose item names the launcher's language reads.
fn game_language() -> &'static str {
    match horizon_launcher::i18n::current().code() {
        "fr" => "fr_fr",
        "de" => "de_de",
        _ => "en_us",
    }
}

/// The account's skin as the preview takes it, 64×64 only: its own from the profile heads'
/// cache, else the default skin (Steve, Alex…) its UUID wears in the game, from the player's
/// prepared game files in `resources`. None (a stand-in figure) when neither reads.
fn skin(account: &account::Account, resources: &std::path::Path) -> Option<(Arc<Texture>, bool)> {
    let own = account.skin.as_ref().and_then(|(url, model)| {
        let cache = backend::data_dir().join("profile-heads");
        let png = horizon_launcher::heads::cached_skin(url, &cache)?;
        Some((skin_texture(&png)?, model == "slim"))
    });
    own.or_else(|| {
        let offline_uuid = account
            .is_local_microsoft()
            .then(|| local_account(&account.name).uuid);
        let uuid = offline_uuid.as_deref().unwrap_or(&account.uuid);
        let (file, slim) = horizon_launcher::heads::default_skin_file(resources, uuid)?;
        Some((skin_texture(&std::fs::read(file).ok()?)?, slim))
    })
}

fn local_skin(name: &str, look: &horizon_launcher::skins::Look) -> Option<(Arc<Texture>, bool)> {
    if !look.skin {
        return None;
    }
    let (file, _) = horizon_launcher::skins::files(&horizon_launcher::skins::dir(), name);
    let image = skin_texture(&std::fs::read(file).ok()?)?;
    Some((image, look.model == horizon_launcher::skins::Model::Slim))
}

/// Whether two skins are the same picture and arms.
fn same_skin(a: &Option<(Arc<Texture>, bool)>, b: &Option<(Arc<Texture>, bool)>) -> bool {
    match (a, b) {
        (Some((a, x)), Some((b, y))) => x == y && a.rgba == b.rgba,
        (None, None) => true,
        _ => false,
    }
}

/// A plain figure's texture, for an account without a skin the preview can read: head and arms,
/// shirt and trousers in three greys, the outer layers empty.
fn plain() -> Texture {
    let mut rgba = vec![0u8; 64 * 64 * 4];
    for y in 0..64 {
        for x in 0..64 {
            let c: [u8; 4] = match (x, y) {
                (0..32, 0..16) | (40..56, 16..32) | (32..48, 48..64) => [196, 196, 204, 255],
                (16..40, 16..32) => [128, 132, 148, 255],
                (0..16, 16..32) | (16..32, 48..64) => [92, 94, 108, 255],
                _ => [0, 0, 0, 0],
            };
            rgba[(y * 64 + x) * 4..][..4].copy_from_slice(&c);
        }
    }
    Texture {
        width: 64,
        height: 64,
        rgba,
    }
}

/// Horizon's stand-in player, the website shop's own (`standInSkin` in horizon-site's
/// `components/shop/model.ts`): original art painted from rows, not Mojang's. The Shop dresses it
/// when the account has no skin the preview can read, so its pictures match the website's.
fn stand_in() -> Texture {
    const PALETTE: [(char, u32); 12] = [
        ('H', 0x3a2a4f),
        ('S', 0xe0a98a),
        ('W', 0xffffff),
        ('E', 0x4b3bb8),
        ('N', 0xc98f72),
        ('M', 0x9a5a4a),
        ('T', 0x5b3fd6),
        ('t', 0x4a32b8),
        ('L', 0xa08cff),
        ('P', 0x23305a),
        ('p', 0x1c2648),
        ('B', 0x1a1a22),
    ];
    // One letter per row of a face (each spread across it), or the face's rows; a lone letter
    // fills the face.
    let rows = |spec: &str, w: usize| -> Vec<String> {
        spec.chars().map(|c| c.to_string().repeat(w)).collect()
    };
    let lit = |r: &[&str]| -> Vec<String> { r.iter().map(|s| s.to_string()).collect() };
    let mirror =
        |r: &[String]| -> Vec<String> { r.iter().map(|s| s.chars().rev().collect()).collect() };
    let one = |c: &str| vec![c.to_owned()];
    let head_side = lit(&[
        "HHHHHHHH", "HHHHHHHH", "HHHHHHSS", "HHHHSSSS", "HHHSSSSS", "HHSSSSSS", "HSSSSSSS",
        "SSSSSSSS",
    ]);
    // top, bottom, right, front, left, back.
    let limb = |spec: &str| -> [Vec<String>; 6] {
        let first = &spec[..1];
        let last = &spec[spec.len() - 1..];
        [
            one(first),
            one(last),
            rows(spec, 4),
            rows(spec, 4),
            rows(spec, 4),
            rows(spec, 4),
        ]
    };
    let leg = || {
        let mut l = limb("PPPPPPPPPPBB");
        l[3] = [rows("PPPPPPP", 4), lit(&["pPPp"]), rows("PPBB", 4)].concat();
        l
    };
    let body_front = [
        lit(&["TTTSSTTT", "TTTTTTTT", "TTLTTTTT", "TTLTTTTT"]),
        rows("TTTTTtPP", 8),
    ]
    .concat();
    // Each box: where its faces start on the skin, its size (w, h, d), its six faces.
    let boxes = [
        (
            (0, 0),
            (8, 8, 8),
            [
                one("H"),
                one("S"),
                head_side.clone(),
                lit(&[
                    "HHHHHHHH", "HHHHHHHH", "HSSSSSSH", "SSSSSSSS", "SWESSEWS", "SSSNNSSS",
                    "SSMMMMSS", "SSSSSSSS",
                ]),
                mirror(&head_side),
                one("H"),
            ],
        ),
        (
            (16, 16),
            (8, 12, 4),
            [
                one("T"),
                one("P"),
                rows("TTTTTTTTTtPP", 4),
                body_front,
                rows("TTTTTTTTTtPP", 4),
                rows("TTTTTTTTTtPP", 8),
            ],
        ),
        ((40, 16), (4, 12, 4), limb("TTTtSSSSSSSS")),
        ((32, 48), (4, 12, 4), limb("TTTtSSSSSSSS")),
        ((0, 16), (4, 12, 4), leg()),
        ((16, 48), (4, 12, 4), leg()),
    ];
    let mut rgba = vec![0u8; 64 * 64 * 4];
    let mut fill = |x: usize, y: usize, w: usize, h: usize, face: &[String]| {
        let widest = face[0].chars().count();
        for j in 0..h {
            let row = &face[j.min(face.len() - 1)];
            for i in 0..w {
                let Some(c) = row.chars().nth(i.min(widest - 1)) else {
                    continue;
                };
                let Some((_, colour)) = PALETTE.iter().find(|(k, _)| *k == c) else {
                    continue;
                };
                let [_, r, g, b] = colour.to_be_bytes();
                rgba[((y + j) * 64 + x + i) * 4..][..4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    };
    for ((u, v), (w, h, d), [top, bottom, right, front, left, back]) in boxes {
        fill(u + d, v, w, d, &top);
        fill(u + d + w, v, w, d, &bottom);
        fill(u, v + d, d, h, &right);
        fill(u + d, v + d, w, h, &front);
        fill(u + d + w, v + d, d, h, &left);
        fill(u + 2 * d + w, v + d, w, h, &back);
    }
    Texture {
        width: 64,
        height: 64,
        rgba,
    }
}

/// `stand_in()`, made once.
fn stand_in_skin() -> Arc<Texture> {
    static STAND_IN: std::sync::LazyLock<Arc<Texture>> =
        std::sync::LazyLock::new(|| Arc::new(stand_in()));
    STAND_IN.clone()
}

/// `plain()`, made once: the views compare skins by their file.
fn plain_skin() -> Arc<Texture> {
    static PLAIN: std::sync::LazyLock<Arc<Texture>> =
        std::sync::LazyLock::new(|| Arc::new(plain()));
    PLAIN.clone()
}

/// The preview uses a 64×64 texture. Legacy PNGs mirror their right limbs into the left slots.
fn skin_texture(png: &[u8]) -> Option<Arc<Texture>> {
    let skin = horizon_launcher::skins::read_skin(png).ok()?;
    let image = if skin.height() == 64 {
        skin
    } else {
        use image::GenericImage;
        let mut image = image::RgbaImage::new(64, 64);
        image.copy_from(&skin, 0, 0).ok()?;
        for limb in [0, 40] {
            let target = if limb == 0 { 16 } else { 32 };
            for (source_x, source_y, target_x, target_y, height) in [
                (4, 16, 4, 48, 4),
                (8, 16, 8, 48, 4),
                (0, 20, 8, 52, 12),
                (4, 20, 4, 52, 12),
                (8, 20, 0, 52, 12),
                (12, 20, 12, 52, 12),
            ] {
                for y in 0..height {
                    for x in 0..4 {
                        let pixel = skin.get_pixel(limb + source_x + 3 - x, source_y + y);
                        image.put_pixel(target + target_x + x, target_y + y, *pixel);
                    }
                }
            }
        }
        image
    };
    Some(Arc::new(Texture {
        width: 64,
        height: 64,
        rgba: image.into_raw(),
    }))
}

/// What the view shows: each slot's item, the hovered card's choice in its own slot.
fn worn_ids(
    equipped: &std::collections::BTreeMap<String, String>,
    hover: Option<&(&'static str, Option<String>)>,
) -> Vec<String> {
    let mut worn = equipped.clone();
    if let Some((slot, item)) = hover {
        match item {
            Some(id) => worn.insert((*slot).to_owned(), id.clone()),
            None => worn.remove(*slot),
        };
    }
    worn.into_values().collect()
}

/// The item files the catalogue names, kept or fetched (a missing one is left out).
fn fetch_items(service: &Service, catalogue: &Catalogue) -> HashMap<String, Arc<Item>> {
    let cache = dir().join("items");
    catalogue
        .items
        .iter()
        .filter(|e| e.theme.is_none())
        .filter_map(|e| Some((e.id.clone(), Arc::new(service.item_cached(e, &cache).ok()?))))
        .collect()
}

/// The catalogue (the kept one's items if the service isn't reached), a session proved with
/// Mojang, what waits sent, then the account's own answer with anything still waiting on top.
fn refresh(
    service: &Service,
    account: &account::Account,
    authenticated: bool,
    trip: &mut Trip,
) -> Result<(), Error> {
    let catalogue = match service.catalogue() {
        Ok(c) => c,
        Err(e) => {
            if let Some(c) = &trip.saved.catalogue {
                trip.items = fetch_items(service, c);
            }
            return Err(e);
        }
    };
    trip.items = fetch_items(service, &catalogue);
    trip.saved.catalogue = Some(catalogue.clone());
    if !authenticated {
        let me = trip.saved.me.get_or_insert_with(|| {
            local_outfit(
                account,
                Some(&catalogue),
                Prefs::load(&backend::game_home()).mine,
            )
        });
        me.uuid.clone_from(&account.uuid);
        me.name.clone_from(&account.name);
        me.claim = catalogue.claim;
        trip.saved.pending.clear();
        return Ok(());
    }
    let synced = service.sync_with_session(
        &account.name,
        &account.uuid,
        &mut trip.session,
        &mut trip.saved,
        |id| account::session::join_server(&account.uuid, id),
    );
    if synced.is_err() {
        trip.saved.me.get_or_insert_with(|| {
            local_outfit(
                account,
                Some(&catalogue),
                Prefs::load(&backend::game_home()).mine,
            )
        });
    }
    synced
}

/// `founder_visor` → "Founder Visor", for the preview's made-up names.
fn title_case(id: &str) -> String {
    id.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The service answered: the game learns whether the account owns a cosmetic, and what it keeps
/// for Show my cosmetics is what the game's switch shows and what the game knows is confirmed,
/// unless a newer wish still waits to be sent.
fn tell_the_game(uuid: &str, saved: &Saved) {
    let Some(me) = &saved.me else {
        return;
    };
    let home = backend::game_home();
    // Whether it owns a cosmetic: the game shows others' to an owner who chose nothing.
    if let Err(e) = prefs::set_owned(&home, uuid, !me.owned.is_empty()) {
        eprintln!("Horizon: the cosmetics ownership is not saved: {e}");
    }
    if saved
        .pending
        .iter()
        .any(|c| matches!(c, Change::Visible(_)))
    {
        return;
    }
    if let Err(e) = prefs::set_confirmed(&home, uuid, me.visible) {
        eprintln!("Horizon: the cosmetics confirmation is not saved: {e}");
    }
    let wish = Prefs::load(&home);
    if wish.mine != me.visible {
        let switches = Prefs {
            mine: me.visible,
            ..wish
        };
        if let Err(e) = switches.save(&home) {
            eprintln!("Horizon: the cosmetics switches are not saved: {e}");
        }
    }
}

fn game_uuid(uuid: &str, saved: &Saved) -> String {
    if uuid.starts_with("msa-offline-") {
        if let Some(me) = &saved.me {
            return format!(
                "{:032x}",
                horizon_platform::protocol::offline_uuid(&me.name)
            );
        }
    }
    uuid.to_owned()
}

/// A day, in the player's time zone (Unix seconds).
fn day(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

impl Launcher {
    fn wardrobe_can_sync(&self) -> bool {
        matches!(self.accounts.player(), account::Player::Microsoft(_))
            && self
                .accounts
                .selected()
                .is_some_and(|account| !account.is_local_microsoft())
    }

    pub(super) fn refresh_local_appearance(&mut self, name: &str) {
        if self.wardrobe_can_sync() {
            return;
        }
        let Some(account) = self
            .wardrobe_account()
            .filter(|a| a.name.eq_ignore_ascii_case(name))
        else {
            return;
        };
        let key = if account.is_local_microsoft() {
            self.accounts.account_look_key(&account)
        } else {
            name
        };
        let current = local_skin(key, &self.accounts.look(key))
            .or_else(|| skin(&account, &self.game_resources()));
        if let Some(w) = self.wardrobe.as_mut().filter(|w| w.uuid == account.uuid) {
            w.skin = current;
            w.shown = None;
        }
    }

    /// On every visit: show the player's kept outfit, then fetch the public catalogue and sync a
    /// verified Microsoft account when one is selected.
    pub(super) fn open_wardrobe(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.wardrobe_account() else {
            self.wardrobe = None;
            return;
        };
        let authenticated = self.wardrobe_can_sync();
        let look_key = if account.is_local_microsoft() {
            self.accounts.account_look_key(&account)
        } else {
            &account.name
        };
        let own_skin = (!authenticated)
            .then(|| local_skin(look_key, &self.accounts.look(look_key)))
            .flatten();
        if self
            .wardrobe
            .as_ref()
            .is_some_and(|w| w.uuid == account.uuid && w.busy)
        {
            return;
        }
        let resources = self.game_resources();
        let keep = self.wardrobe.take().filter(|w| w.uuid == account.uuid);
        let mut saved = Saved::load(&dir(), &account.uuid);
        if !authenticated {
            let me = saved.me.get_or_insert_with(|| {
                local_outfit(
                    &account,
                    saved.catalogue.as_ref(),
                    Prefs::load(&backend::game_home()).mine,
                )
            });
            me.uuid.clone_from(&account.uuid);
            me.name.clone_from(&account.name);
            saved.pending.clear();
        }
        let slot = keep.as_ref().map_or("head", |w| w.slot);
        // A session still live from the last visit is reused by the refresh.
        let session = keep.as_ref().and_then(|w| w.session.clone());
        // The view keeps its camera from the last visit.
        let viewer = keep.as_ref().and_then(|w| w.viewer.clone());
        self.wardrobe = Some(Wardrobe {
            uuid: account.uuid.clone(),
            saved: saved.clone(),
            deferred: Vec::new(),
            items: keep.map(|w| w.items).unwrap_or_default(),
            styles: if authenticated {
                Vec::new()
            } else {
                local::collection(&horizon_launcher::wardrobe::local_outfit_dir(&account.name))
            },
            local_items: if authenticated {
                Default::default()
            } else {
                horizon_cosmetics::local::outfit(&horizon_launcher::wardrobe::local_outfit_dir(
                    &account.name,
                ))
            },
            session: session.clone(),
            skin: own_skin.clone().or_else(|| skin(&account, &resources)),
            status: Status::Loading,
            busy: true,
            slot,
            hover: None,
            viewer,
            shown: None,
            dragging: false,
            toast: None,
        });
        let task = cx.background_executor().spawn(async move {
            let service = Service::live();
            let mut trip = Trip {
                uuid: account.uuid.clone(),
                saved,
                items: HashMap::new(),
                session,
                result: Ok(()),
            };
            trip.result = refresh(&service, &account, authenticated, &mut trip);
            // The account's own skin may have reached the profile heads' cache meanwhile (its
            // first download runs at start, beside this).
            (trip, authenticated.then(|| skin(&account, &resources)))
        });
        cx.spawn(async move |this, cx| {
            let (trip, skin) = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.wardrobe.as_ref().is_none_or(|w| w.uuid != trip.uuid) {
                    return;
                }
                if let (Some(w), Some(skin)) = (this.wardrobe.as_mut(), skin) {
                    if !same_skin(&w.skin, &skin) {
                        w.skin = skin;
                    }
                }
                this.wardrobe_back(trip, None);
                cx.notify();
            });
        })
        .detach();
    }

    /// Wardrobe and the public Shop remain reachable with any player, including offline names.
    pub(super) fn wardrobe_shown(&self) -> bool {
        true
    }

    /// The player whose local outfit the page shows. Offline names have their own saved outfit.
    fn wardrobe_account(&self) -> Option<account::Account> {
        match self.accounts.player() {
            account::Player::Microsoft(_) => self.accounts.selected().cloned(),
            account::Player::Offline(name) => Some(local_account(&name)),
            account::Player::GameName if self.accounts.game_name_removed => None,
            account::Player::GameName => account::game_offline_name()
                .map(|name| local_account(&name))
                .map_err(|error| {
                    eprintln!("Horizon: the offline player name is unavailable: {error}")
                })
                .ok(),
        }
    }

    /// A trip came back: keep what it learnt, say how it went.
    fn wardrobe_back(&mut self, mut trip: Trip, done: Option<String>) {
        let local_only = !self.wardrobe_can_sync();
        let Some(w) = self.wardrobe.as_mut() else {
            return;
        };
        if w.uuid != trip.uuid {
            return;
        }
        for change in w.deferred.drain(..) {
            if local_only {
                if let Some(me) = trip.saved.me.as_mut() {
                    me.apply(&change);
                }
            } else {
                trip.saved.change(change);
            }
        }
        if let Err(e) = trip.saved.save(&dir(), &w.uuid) {
            eprintln!("Horizon: the outfit is not saved: {e}");
        }
        w.busy = false;
        if !trip.items.is_empty() {
            w.items = trip.items;
        }
        w.session = trip.session;
        w.saved = trip.saved;
        if trip.result.is_ok() {
            tell_the_game(&game_uuid(&w.uuid, &w.saved), &w.saved);
        }
        w.status = match trip.result {
            Ok(()) => Status::Ready,
            Err(Error::Offline) => Status::Offline,
            Err(Error::Account(e)) => Status::Account(tr(&e).into()),
            Err(e) => {
                let host = Service::live().host().to_owned();
                let code = match e {
                    Error::Service(c) => c.to_string(),
                    other => format!("{other:?}"),
                };
                let at = chrono::Local::now().format("%Y-%m-%d %H:%M");
                Status::Failed(format!("{host} · {code} · {at}"))
            }
        };
        let said = match (&w.status, done) {
            (Status::Ready, Some(done)) => Some(done),
            (Status::Ready, None) => None,
            (_, Some(_)) => {
                Some(tr("Couldn't sync your outfit. It'll try again when you're online.").into())
            }
            (_, None) => None,
        };
        w.toast = said.map(|s| (s, Instant::now()));
        self.restyle = true;
    }

    /// Wear `item` in `slot` (None: nothing there), or turn Show my cosmetics on or off: at once
    /// here and on disk, then on the service.
    fn wardrobe_change(&mut self, change: Change, cx: &mut Context<Self>) {
        let local_only = !self.wardrobe_can_sync();
        let lang = game_language();
        let Some(w) = self.wardrobe.as_mut() else {
            return;
        };
        if w.busy {
            w.deferred.push(change.clone());
        }
        let done: String = match &change {
            Change::Equip { item: Some(id), .. } => {
                let name = (w.saved.catalogue.iter())
                    .flat_map(|c| &c.items)
                    .find(|e| &e.id == id)
                    .map_or(id.as_str(), |e| e.name(lang));
                trf(
                    "Equipped {name}. Others see it the next time they meet you.",
                    &[("name", name)],
                )
            }
            Change::Equip { item: None, .. } => {
                tr("Taken off. Others see it the next time they meet you.").into()
            }
            Change::Visible(true) => tr("Other players see your cosmetics again.").into(),
            Change::Visible(false) => tr("Other players see you without your cosmetics.").into(),
        };
        if let Change::Visible(on) = change {
            // The game's switch shows the wish at once; its confirmation follows the service.
            let home = backend::game_home();
            let switches = Prefs {
                mine: on,
                ..Prefs::load(&home)
            };
            if let Err(e) = switches.save(&home) {
                eprintln!("Horizon: the cosmetics switches are not saved: {e}");
            }
        }
        if local_only {
            if let Some(me) = w.saved.me.as_mut() {
                me.apply(&change);
            }
        } else {
            w.saved.change(change);
        }
        if let Err(e) = w.saved.save(&dir(), &w.uuid) {
            eprintln!("Horizon: the outfit is not saved: {e}");
        }
        self.restyle = true;
        let Some(w) = self.wardrobe.as_mut() else {
            return;
        };
        if local_only {
            w.toast = Some((tr("Saved on this computer.").into(), Instant::now()));
            return;
        }
        let Some(session) = w.session.clone().filter(|s| s.live()) else {
            // Offline, or the session ended: it waits, and the next visit sends it.
            w.toast = Some((
                tr("Saved on this computer. It syncs when you're back online.").into(),
                Instant::now(),
            ));
            return;
        };
        if w.busy {
            return;
        }
        w.busy = true;
        let (uuid, mut saved) = (w.uuid.clone(), w.saved.clone());
        let task = cx.background_executor().spawn(async move {
            let result = Service::live().sync(&session, &mut saved);
            Trip {
                uuid,
                saved,
                items: HashMap::new(),
                session: None,
                result,
            }
        });
        self.wardrobe_wait(task, done, cx);
    }

    /// "Claim for free" (only where `Claim::here`: the service says Paddle doesn't sell where the
    /// player is): the founder set at once, through the session proved with Mojang.
    fn wardrobe_claim(&mut self, cx: &mut Context<Self>) {
        if !self.shop_verified() {
            return;
        }
        let Some(w) = self.wardrobe.as_mut() else {
            return;
        };
        if w.busy {
            return;
        }
        let Some(session) = w.session.clone().filter(|s| s.live()) else {
            w.toast = Some((Error::SignedOut.message(), Instant::now()));
            return;
        };
        w.busy = true;
        let (uuid, mut saved) = (w.uuid.clone(), w.saved.clone());
        let task = cx.background_executor().spawn(async move {
            let result = Service::live().claim(&session).map(|mut me| {
                for change in &saved.pending {
                    me.apply(change);
                }
                saved.me = Some(me);
            });
            // Paddle sells where the player is now: the Shop offers its free checkout instead.
            if result.as_ref().is_err_and(Error::use_checkout) {
                if let Some(me) = saved.me.as_mut() {
                    me.claim.one_click = false;
                }
            }
            let said = match &result {
                Ok(()) => tr("The Founder Set is yours.").to_string(),
                Err(e) => e.message(),
            };
            let trip = Trip {
                uuid,
                saved,
                items: HashMap::new(),
                session: None,
                // The page itself still stands when the service refuses: say why instead.
                result: result.or_else(|e| if e.retry_later() { Err(e) } else { Ok(()) }),
            };
            (trip, said)
        });
        cx.spawn(async move |this, cx| {
            let (trip, said) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.wardrobe_back(trip, Some(said));
                cx.notify();
            });
            cx.background_executor().timer(TOAST).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn wardrobe_wait(&mut self, task: gpui::Task<Trip>, done: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let trip = task.await;
            let _ = this.update(cx, |this, cx| {
                this.wardrobe_back(trip, Some(done));
                cx.notify();
            });
            // Let the line go.
            cx.background_executor().timer(TOAST).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// `HORIZON_LAUNCHER_PAGE=wardrobe` (or `shop`) in a development build: the page for a made-up account
    /// that owns the items of `HORIZON_COSMETICS_LOCAL` and wears the first of each slot, for
    /// screenshots. Nothing is asked of Mojang or the service, and nothing is saved.
    /// `HORIZON_WARDROBE_STATE=offline|failed|empty|no_paddle` shows that state instead, and
    /// `HORIZON_COSMETICS_CATALOGUE=<file>` the shop of a saved `GET /v1/catalogue`.
    pub(super) fn wardrobe_preview(&mut self) {
        use horizon_launcher::wardrobe::{Claim, Entry, Me, Purchase};
        let Some(dir) = std::env::var_os("HORIZON_COSMETICS_LOCAL") else {
            return;
        };
        let mut items: Vec<Item> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Item::parse(&std::fs::read(e.path()).ok()?).ok())
            .collect();
        // The founder set's order: head, shirt, back, name tag.
        let order = |i: &Item| {
            use horizon_cosmetics::Slot::*;
            [Head, Torso, Back, Shoulder, Companion, Trail, Aura, NameTag]
                .iter()
                .position(|s| *s == i.slot)
        };
        items.sort_by(|a, b| order(a).cmp(&order(b)).then(a.id.cmp(&b.id)));
        let slot = |i: &Item| match i.slot {
            horizon_cosmetics::Slot::Head => "head",
            horizon_cosmetics::Slot::Back => "back",
            horizon_cosmetics::Slot::Torso => "torso",
            horizon_cosmetics::Slot::Shoulder => "shoulder",
            horizon_cosmetics::Slot::NameTag => "name_tag",
            horizon_cosmetics::Slot::Emote => "emote",
            horizon_cosmetics::Slot::Companion => "companion",
            horizon_cosmetics::Slot::Trail => "trail",
            horizon_cosmetics::Slot::Aura => "aura",
        };
        let state = std::env::var("HORIZON_WARDROBE_STATE").unwrap_or_default();
        let mut equipped = std::collections::BTreeMap::new();
        for i in &items {
            equipped
                .entry(slot(i).to_owned())
                .or_insert_with(|| i.id.clone());
        }
        // `HORIZON_COSMETICS_CATALOGUE=<file>`: a catalogue as the service answers it (prices,
        // sets, collections), the account owning only its founder set.
        let sold: Option<Catalogue> = std::env::var_os("HORIZON_COSMETICS_CATALOGUE")
            .and_then(|f| serde_json::from_slice(&std::fs::read(f).ok()?).ok());
        let mut ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
        if let Some(c) = &sold {
            ids.retain(|id| c.claim.items.contains(id));
            equipped.retain(|_, id| ids.contains(id));
        }
        let claim = Claim {
            state: ClaimState::Open,
            items: ids.clone(),
            starts_at: Some(1_793_000_000),
            ends_at: Some(1_795_000_000),
            claimed: Some(state != "empty" && state != "no_paddle"),
            open: true,
            preview: false,
            one_click: state == "no_paddle",
        };
        let empty = state == "empty" || state == "no_paddle";
        // Orders as the service keeps them, newest first.
        let orders = vec![
            Purchase {
                transaction_id: "txn_01k9preview2".into(),
                item: ids.first().cloned().unwrap_or_default(),
                amount: 299,
                currency: "CHF".into(),
                status: "paid".into(),
                at: 1_793_100_000,
            },
            Purchase {
                transaction_id: "txn_01k9preview1".into(),
                item: "founder_set".into(),
                amount: 0,
                currency: "CHF".into(),
                status: "paid".into(),
                at: 1_792_900_000,
            },
        ];
        let catalogue = Catalogue {
            items: items
                .iter()
                .map(|i| Entry {
                    id: i.id.clone(),
                    hash: String::new(),
                    slot: slot(i).to_owned(),
                    names: [("en_us".to_owned(), title_case(&i.id))].into(),
                    ..Default::default()
                })
                .collect(),
            claim: claim.clone(),
            currencies: Vec::new(),
            sets: Vec::new(),
            collections: Vec::new(),
            supporter: None,
        };
        let catalogue = match sold {
            Some(c) => Catalogue {
                claim: claim.clone(),
                ..c
            },
            None => catalogue,
        };
        let account = account::Account {
            uuid: "00000000000000000000000000000001".into(),
            name: "Preview".into(),
            skin: None,
            cape: None,
            local: None,
        };
        let mut saved = Saved {
            me: Some(Me {
                uuid: account.uuid.clone(),
                name: account.name.clone(),
                owned: if empty { Vec::new() } else { ids },
                equipped: if empty { Default::default() } else { equipped },
                visible: true,
                claim,
                purchases: if empty { Vec::new() } else { orders },
            }),
            catalogue: Some(catalogue),
            pending: Vec::new(),
        };
        if state == "offline" {
            saved.change(Change::Equip {
                slot: "head".into(),
                item: None,
            });
        }
        // A page switch reads accounts.json again, which doesn't hold this one: switch first.
        // `HORIZON_LAUNCHER_PAGE=shop`: the Shop, the founder set tried on.
        let shop = std::env::var("HORIZON_LAUNCHER_PAGE").as_deref() == Ok("shop");
        self.go(if shop { Page::Shop } else { Page::Wardrobe });
        if shop {
            self.shop.preview();
        }
        self.accounts.accounts.push(account.clone());
        self.owner = Some(true);
        self.wardrobe = Some(Wardrobe {
            uuid: account.uuid.clone(),
            saved,
            deferred: Vec::new(),
            items: items
                .into_iter()
                .map(|i| (i.id.clone(), Arc::new(i)))
                .collect(),
            local_items: Default::default(),
            styles: Vec::new(),
            session: (state != "empty")
                .then(|| Arc::new(Session::preview(&account.uuid, &account.name))),
            // `HORIZON_COSMETICS_SKIN=<png>`: a skin to wear.
            skin: std::env::var_os("HORIZON_COSMETICS_SKIN")
                .and_then(|f| skin_texture(&std::fs::read(f).ok()?))
                .map(|s| (s, false)),
            status: match state.as_str() {
                "offline" => Status::Offline,
                "failed" => {
                    Status::Failed("cosmetics.playhorizon.dev · 503 · 2026-11-02 21:40".into())
                }
                _ => Status::Ready,
            },
            busy: false,
            slot: "head",
            hover: None,
            viewer: None,
            shown: None,
            dragging: false,
            toast: None,
        });
        self.wardrobe_reload = false;
        self.restyle = true;
    }

    /// The player in 3D, handed what it wears now (with the hovered card's item tried on) when
    /// that changed: after this frame, so that the page never reads the view while it renders.
    fn wardrobe_dress(&mut self, cx: &mut Context<Self>) -> Option<gpui::Entity<Viewer>> {
        let w = self.wardrobe.as_mut()?;
        let me = w.saved.me.as_ref()?;
        let viewer = w
            .viewer
            .get_or_insert_with(|| cx.new(|_| Viewer::new()))
            .clone();
        let (skin, slim) = w.skin.clone().unwrap_or_else(|| (plain_skin(), false));
        let mut items: Vec<_> = worn_ids(&me.equipped, w.hover.as_ref())
            .iter()
            .filter_map(|id| w.items.get(id))
            .filter(|item| item.slot != Slot::NameTag)
            .cloned()
            .collect();
        if !w.styles.is_empty() {
            items = SLOTS
                .iter()
                .filter_map(|(slot, _)| w.local_preview(slot))
                .filter(|item| item.slot != Slot::NameTag)
                .cloned()
                .collect();
        }
        let outfit = Outfit { skin, slim, items };
        if w.shown.as_ref() != Some(&outfit) {
            w.shown = Some(outfit.clone());
            let motion = crate::sky::motion() != crate::sky::Motion::Still;
            let to = viewer.clone();
            cx.defer(move |cx| to.update(cx, |v, cx| v.dress(outfit, motion, cx)));
        }
        Some(viewer)
    }

    /// A name tag style's mark (`Marks` keeps it).
    fn wardrobe_mark(item: &Item, scale: f32) -> Arc<RenderImage> {
        let t = &item.texture;
        let texels: Vec<[u8; 4]> = t.rgba.as_chunks::<4>().0.to_vec();
        art::bake(&texels, t.width as usize, t.height as usize, 2., scale)
    }

    fn equip_local_style(&mut self, slot: &str, choice: Option<usize>) {
        let Some(account) = self
            .wardrobe_account()
            .filter(|_| !self.wardrobe_can_sync())
        else {
            return;
        };
        let Some(w) = self.wardrobe.as_mut().filter(|w| w.uuid == account.uuid) else {
            return;
        };
        let dir = horizon_launcher::wardrobe::local_outfit_dir(&account.name);
        let chosen = choice.and_then(|index| w.styles.get(index));
        if choice.is_some() && chosen.is_none() {
            return;
        }
        let result = local::equip(&dir, slot, chosen);
        let message = match result {
            Ok(()) => {
                w.local_items = horizon_cosmetics::local::outfit(&dir);
                w.styles = local::collection(&dir);
                w.shown = None;
                w.hover = None;
                tr("Outfit saved. Launch Horizon to wear it in game.").to_string()
            }
            Err(error) => error,
        };
        w.toast = Some((message, Instant::now()));
    }

    fn choose_local_cosmetics(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self
            .wardrobe_account()
            .filter(|_| !self.wardrobe_can_sync())
        else {
            return;
        };
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr("Import cosmetic JSON files").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let uuid = account.uuid;
            let (items, styles, errors) = cx
                .background_executor()
                .spawn(async move {
                    let errors: Vec<_> = paths
                        .iter()
                        .filter_map(|path| {
                            horizon_launcher::wardrobe::import_local_cosmetic(&account.name, path)
                                .err()
                                .map(|error| format!("{}: {error}", path.display()))
                        })
                        .collect();
                    let items = horizon_cosmetics::local::outfit(
                        &horizon_launcher::wardrobe::local_outfit_dir(&account.name),
                    );
                    (
                        items,
                        local::collection(&horizon_launcher::wardrobe::local_outfit_dir(
                            &account.name,
                        )),
                        errors,
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(w) = this.wardrobe.as_mut().filter(|w| w.uuid == uuid) {
                    w.local_items = items;
                    w.styles = styles;
                    w.hover = None;
                    w.shown = None;
                    w.toast = Some((
                        if errors.is_empty() {
                            tr("Local cosmetics saved. They appear next time you launch Horizon.")
                                .into()
                        } else {
                            errors.join("\n")
                        },
                        Instant::now(),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn wardrobe_page(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let reload = std::mem::take(&mut self.wardrobe_reload);
        if reload || self.wardrobe.is_none() {
            self.open_wardrobe(cx);
        }
        // An account that owns nothing finds the link in the empty state instead of the header.
        let owns_nothing = self.wardrobe_can_sync()
            && self
                .wardrobe
                .as_ref()
                .filter(|w| matches!(w.status, Status::Loading | Status::Ready))
                .and_then(|w| w.saved.me.as_ref())
                .is_some_and(|me| me.owned.is_empty());
        let header = page_header(
            "Wardrobe",
            if self.wardrobe_can_sync() {
                "What you wear in every Horizon world and server. Changes reach other players the next \
                 time they see you."
            } else {
                "All local styles are available. Hover to preview, then choose an item to wear on this device."
            },
            &t,
        );
        // The button sits beside the title, level with it.
        let header = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(24.))
            .child(header.flex_1().min_w_0())
            .when(!owns_nothing, |d| {
                d.child(
                    div()
                        .flex_none()
                        .pt(px(if t.glass {
                            40. - glass::CONTENT_INSET + 5.
                        } else {
                            4.
                        }))
                        .child(self.shop_link("wardrobe-shop", cx)),
                )
            });
        let page = div().flex().flex_col().gap(px(24.)).child(header);
        let mut page = page;
        if !self.wardrobe_can_sync() {
            if let Some(player) = self.wardrobe_account() {
                let xbox = player.is_local_microsoft().then(|| player.uuid.clone());
                let name = player.name;
                let key = xbox.as_deref().unwrap_or(&name);
                let open = self.skin.as_ref().is_some_and(|p| p.key == key);
                let toggle = button(
                    "wardrobe-looks",
                    if open {
                        "Close skins and capes"
                    } else {
                        "Skins and capes"
                    },
                    Kind::Primary,
                    &t,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(uuid) = &xbox {
                        this.open_account_appearance(uuid);
                    } else {
                        this.open_skin(name.clone());
                    }
                    cx.notify();
                }));
                page = page.child(div().flex().child(toggle));
                if open {
                    page = page.children(self.skin_panel(cx));
                }
            }
        }
        let viewer = self.wardrobe_dress(cx);
        let search = self
            .field(Field::WardrobeSearch, tr("Search your cosmetics"), 280., cx)
            .w_full();
        let query = self
            .servers
            .value(Field::WardrobeSearch)
            .trim()
            .to_lowercase();
        let searching = !query.is_empty();
        let Some(w) = self.wardrobe.as_ref() else {
            return page.child(ui::text(14., FontWeight::NORMAL, ink::BODY).child(tr(
                "The local player name is unavailable. Choose an offline name in Settings and try again.",
            )));
        };
        let page =
            page.children(self.wardrobe_banner(w, cx))
                .when(!self.wardrobe_can_sync(), |page| {
                    let import = button(
                        "wardrobe-import-local",
                        "Import local cosmetics…",
                        Kind::Secondary,
                        &t,
                    )
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.choose_local_cosmetics(cx)),
                    );
                    let folder = button(
                        "wardrobe-local-folder",
                        "Open local cosmetics folder",
                        Kind::Ghost,
                        &t,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(account) = this.wardrobe_account() {
                            let dir = horizon_launcher::wardrobe::local_outfit_dir(&account.name);
                            if std::fs::create_dir_all(&dir).is_ok() {
                                cx.open_with_system(&dir);
                            }
                        }
                    }));
                    page.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(import)
                            .child(folder),
                    )
                });
        let Some(me) = w.saved.me.clone() else {
            // Nothing kept yet: the first answer is on its way.
            let skeleton = |h: f32| {
                div()
                    .h(px(h))
                    .w_full()
                    .rounded(px(radius::ROW))
                    .bg(ui::white(0.06))
            };
            return page.child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(
                        div()
                            .w(px(260.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .children((0..SLOTS.len()).map(|_| skeleton(52.))),
                    )
                    .child(div().flex_1().child(skeleton(viewer::H + 80.))),
            );
        };
        let local_only = !self.wardrobe_can_sync() && !w.styles.is_empty();
        let lang = game_language();
        let entries = w
            .saved
            .catalogue
            .as_ref()
            .map(|c| c.items.clone())
            .unwrap_or_default();
        let name_of = |id: &str| {
            entries
                .iter()
                .find(|e| e.id == id)
                .map_or(id.to_owned(), |e| e.name(lang).to_owned())
        };
        // The slots, one row each.
        let mut slots = glass::plate(radius::PANEL)
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(8.))
            .w(px(240.))
            .flex_none();
        for (i, (slot, label)) in SLOTS.into_iter().enumerate() {
            let owns = entries
                .iter()
                .any(|e| e.slot == slot && me.owned.contains(&e.id));
            let under = if local_only {
                w.local_items
                    .iter()
                    .find(|i| local::slot_name(i.slot) == slot)
                    .map(|i| {
                        w.styles
                            .iter()
                            .find(|s| s.item.id == i.id)
                            .map(|s| s.label.clone())
                            .unwrap_or_else(|| i.id.replace('_', " "))
                    })
                    .unwrap_or_else(|| tr("Nothing equipped").to_string())
            } else {
                match me.equipped.get(slot) {
                    Some(id) => name_of(id),
                    None if owns => tr("Nothing equipped").into(),
                    None => tr("None owned yet").into(),
                }
            };
            let chosen = w.slot == slot;
            slots = slots.child(
                keyboard(div().id(("wardrobe-slot", i)), &t)
                    .flex()
                    .flex_col()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(radius::ROW))
                    .cursor_pointer()
                    .when(chosen, |d| d.bg(ui::white(fill::ACTIVE)))
                    .when(!chosen, |d| d.hover(|s| s.bg(ui::white(0.05))))
                    .child(ui::text(14., FontWeight::MEDIUM, ink::FULL).child(tr(label)))
                    .child(ui::text(12., FontWeight::NORMAL, ink::NOTE).child(under))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(w) = &mut this.wardrobe {
                            w.slot = slot;
                            w.hover = None;
                        }
                        cx.notify();
                    })),
            );
        }
        // The player, with the name tag style over the head.
        let tag = if local_only {
            w.local_preview("name_tag")
        } else {
            me.equipped.get("name_tag").and_then(|id| w.items.get(id))
        }
        .filter(|i| i.tag.is_some());
        let tag_id = tag.map(|i| &i.id);
        let line = tag
            .and_then(|i| i.tag)
            .map(|g| gpui::rgb(u32::from_be_bytes([0, g.line[0], g.line[1], g.line[2]])));
        let mark = tag.zip(tag_id).map(|(i, id)| {
            let scale = self.scale;
            // The catalogue's hash names the item's file: a new file under the id is a new mark.
            let hash = entries
                .iter()
                .find(|e| &e.id == id)
                .map_or("", |e| e.hash.as_str());
            self.wardrobe_marks
                .get_or_bake(id, hash, scale, || Self::wardrobe_mark(i, scale))
                .clone()
        });
        // As the game draws it: Horizon's mark before the name (unless the game's "Show me as a
        // Horizon player" is off), the style's badge after it.
        let horizon = prefs::listed(&backend::game_home()).then(|| {
            let scale = self.scale;
            self.wardrobe_marks
                .get_or_bake("horizon", "mark", scale, || {
                    art::bake(&horizon_cosmetics::mark::texels(), 8, 8, 2., scale)
                })
                .clone()
        });
        let name_tag = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(3.))
            .bg(gpui::rgba(0x0000_0066))
            .children(horizon.map(|m| gpui::img(m).size(px(16.))))
            .child(
                div()
                    .font_family(theme::MONO)
                    .text_size(px(13.))
                    .text_color(gpui::white())
                    .child(me.name.clone()),
            )
            .children(mark.map(|m| gpui::img(m).size(px(16.))))
            .when_some(line, |d, c| d.border_b_2().border_color(c));
        let reset = button("wardrobe-reset", "Reset view", Kind::Ghost, &t).on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                if let Some(v) = this.wardrobe.as_ref().and_then(|w| w.viewer.clone()) {
                    v.update(cx, |v, cx| v.reset(cx));
                }
            },
        ));
        let turn = |id: &'static str, dx: f32, label: &'static str, cx: &mut Context<Self>| {
            let arrow = ui::icon("arrow-right-01", 17., ui::white(ink::SOFT)).when(dx < 0., |i| {
                i.with_transformation(gpui::Transformation::rotate(gpui::radians(
                    std::f32::consts::PI,
                )))
            });
            keyboard(
                div()
                    .id(id)
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(34.))
                    .rounded(px(radius::CONTROL))
                    .cursor_pointer()
                    .hover(|s| s.bg(ui::white(fill::HOVER)))
                    .child(arrow),
                &t,
            )
            .tooltip(ui::tip(tr(label)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(v) = this.wardrobe.as_ref().and_then(|w| w.viewer.clone()) {
                    v.update(cx, |v, cx| v.turn(dx, cx));
                }
            }))
        };
        let controls = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(turn("wardrobe-turn-left", -90., "Turn left", cx))
            .child(
                ui::text(12., FontWeight::NORMAL, ink::NOTE)
                    .child(tr("Drag to turn, scroll to zoom.")),
            )
            .child(turn("wardrobe-turn-right", 90., "Turn right", cx))
            .child(reset);
        let player = glass::plate(radius::PANEL)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .flex_1()
            .min_w(px(240.))
            .p(px(20.))
            .child(name_tag)
            .child(
                div()
                    .w(px(viewer::W))
                    .h(px(viewer::H))
                    .children(viewer.map(|v| {
                        viewer::frame(
                            v,
                            (viewer::W, viewer::H),
                            w.dragging,
                            Self::wardrobe_drag(cx),
                        )
                    })),
            )
            .child(controls);
        // What the account owns for the chosen slot, "Nothing" first.
        let slot = w.slot;
        let label = SLOTS.iter().find(|(s, _)| *s == slot).map_or("", |s| s.1);
        let founder = &me.claim.items;
        let wearing = if local_only {
            w.local_items
                .iter()
                .find(|i| local::slot_name(i.slot) == slot)
                .map(|i| i.id.clone())
        } else {
            me.equipped.get(slot).cloned()
        };
        let mut cards = div().flex().flex_wrap().gap(px(8.));
        let card = |id: SharedString, title: String, under: String, on: bool| {
            let look = ui::look();
            keyboard(div().id(id), &t)
                .flex()
                .flex_col()
                .gap(px(2.))
                .w(px(136.))
                .p(px(12.))
                .rounded(px(radius::LARGE))
                .cursor_pointer()
                .bg(ui::white(0.045))
                .when(on, |d| {
                    d.border_2().border_color(ui::color(if ui::light() {
                        look.accent
                    } else {
                        look.accent_soft
                    }))
                })
                .when(!on, |d| {
                    d.border_1()
                        .border_color(ui::white(0.10))
                        .hover(|s| s.bg(ui::white(0.08)))
                })
                .child(ui::text(14., FontWeight::MEDIUM, ink::FULL).child(title))
                .child(if on {
                    purchases::chip(true, under).mt(px(2.)).self_start()
                } else {
                    ui::text(12., FontWeight::NORMAL, ink::NOTE).child(under)
                })
        };
        let nothing = (!searching).then(|| {
            card(
                format!("wardrobe-none-{slot}").into(),
                tr("Nothing").into(),
                tr("Take it off").into(),
                wearing.is_none(),
            )
            .on_hover(Self::wardrobe_try_on(slot, None, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if local_only {
                    this.equip_local_style(slot, None);
                    cx.notify();
                    return;
                }
                this.wardrobe_change(
                    Change::Equip {
                        slot: slot.into(),
                        item: None,
                    },
                    cx,
                );
                cx.notify();
            }))
        });
        cards = cards.children(nothing);
        let slot_label = |s: &str| SLOTS.iter().find(|(id, _)| *id == s).map(|x| (x.0, x.1));
        let mut found = 0;
        if local_only {
            for (index, style) in w.styles.iter().enumerate() {
                let slot = local::slot_name(style.item.slot);
                let Some((_, title)) = slot_label(slot) else {
                    continue;
                };
                if searching {
                    if !style.label.to_lowercase().contains(&query)
                        && !tr(title).to_lowercase().contains(&query)
                    {
                        continue;
                    }
                } else if slot != w.slot {
                    continue;
                }
                found += 1;
                let on = w
                    .local_items
                    .iter()
                    .any(|i| i.id == style.item.id && i.slot == style.item.slot);
                let detail = if on {
                    tr("Equipped")
                } else if searching {
                    tr(title)
                } else {
                    tr("Equip")
                };
                cards = cards.child(
                    card(
                        format!("style-{index}").into(),
                        style.label.clone(),
                        detail.to_owned(),
                        on,
                    )
                    .on_hover(Self::wardrobe_try_on(slot, Some(style.item.id.clone()), cx))
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.equip_local_style(slot, Some(index));
                            cx.notify();
                        },
                    )),
                );
            }
        }
        for e in entries
            .iter()
            .filter(|e| !local_only && me.owned.contains(&e.id))
        {
            let Some((slot, slot_name)) = slot_label(&e.slot) else {
                continue;
            };
            let hit = if searching {
                let name = e.name(lang).to_lowercase();
                name.contains(&query) || tr(slot_name).to_lowercase().contains(&query)
            } else {
                slot == w.slot
            };
            if !hit {
                continue;
            }
            found += 1;
            let wearing = me.equipped.get(slot).cloned();
            let on = wearing.as_deref() == Some(e.id.as_str());
            let under = match (on, founder.contains(&e.id)) {
                (true, _) => tr("Equipped").to_string(),
                // While searching, each card says which slot it goes in.
                (false, _) if searching => tr(slot_name).to_string(),
                (false, true) => tr("Founder set").to_string(),
                (false, false) => tr("Yours").to_string(),
            };
            let id = e.id.clone();
            cards = cards.child(
                card(
                    format!("wardrobe-item-{}", e.id).into(),
                    e.name(lang).to_owned(),
                    under,
                    on,
                )
                .on_hover(Self::wardrobe_try_on(slot, Some(e.id.clone()), cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.wardrobe_change(
                        Change::Equip {
                            slot: slot.into(),
                            item: Some(id.clone()),
                        },
                        cx,
                    );
                    cx.notify();
                })),
            );
        }
        let owned = glass::plate(radius::PANEL)
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .w(px(312.))
            .flex_none()
            .child(search)
            .child(
                ui::text(16., FontWeight::SEMIBOLD, ink::FULL).child(if searching {
                    tr("Found").to_string()
                } else {
                    tr(label).to_string()
                }),
            )
            .when(searching && found == 0, |d| {
                d.child(
                    ui::text(13., FontWeight::NORMAL, ink::NOTE)
                        .child(tr("No matching cosmetics. Try another word.")),
                )
            })
            .child(cards);
        let page = page
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(slots)
                    .child(player)
                    .child(owned),
            )
            .child(self.wardrobe_switches(me.visible, !me.owned.is_empty(), cx))
            .children(self.purchase_history(w.saved.catalogue.as_ref(), &me));
        let toast = w
            .toast
            .as_ref()
            .filter(|(_, at)| at.elapsed() < TOAST)
            .map(|(s, _)| s.clone());
        page.children(toast.map(|s| {
            div().flex().justify_center().child(
                glass::float(radius::POPOVER).px(px(16.)).py(px(12.)).child(
                    ui::text(13., FontWeight::NORMAL, ink::FULL)
                        .relative()
                        .child(s),
                ),
            )
        }))
    }

    /// The Wardrobe's one way to the Shop tab, a plain secondary button (the Shop has the
    /// cosmetics to try on and buy; paying happens on playhorizon.dev).
    fn shop_link(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = "Get more cosmetics";
        button(id, label, Kind::Secondary, &self.theme).on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                this.go(Page::Shop);
                cx.notify();
            },
        ))
    }

    /// Sets whether the pointer turns the view, for its hand.
    fn wardrobe_drag(cx: &mut Context<Self>) -> impl Fn(bool, &mut App) + Clone + 'static {
        let page = cx.entity().downgrade();
        move |on, cx: &mut App| {
            let _ = page.update(cx, |this, cx| {
                if let Some(w) = this.wardrobe.as_mut().filter(|w| w.dragging != on) {
                    w.dragging = on;
                    cx.notify();
                }
            });
        }
    }

    /// Hovering a card tries its item on in the view (None: takes the slot's off); leaving it
    /// takes it back off.
    fn wardrobe_try_on(
        slot: &'static str,
        item: Option<String>,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let page = cx.entity().downgrade();
        move |over: &bool, _: &mut Window, cx: &mut App| {
            let _ = page.update(cx, |this, cx| {
                let Some(w) = &mut this.wardrobe else {
                    return;
                };
                let card = (slot, item.clone());
                if *over {
                    w.hover = Some(card);
                } else if w.hover.as_ref() == Some(&card) {
                    w.hover = None;
                }
                cx.notify();
            });
        }
    }

    /// Over the page: offline, a failure, or an account that owns nothing yet.
    fn wardrobe_banner(&self, w: &Wardrobe, cx: &mut Context<Self>) -> Option<Div> {
        if !self.wardrobe_can_sync() && !w.styles.is_empty() {
            return None;
        }
        let t = self.theme;
        let row = |said: String| {
            glass::plate(radius::PANEL)
                .flex()
                .items_center()
                .gap(px(16.))
                .p(px(16.))
                .child(
                    ui::text(14., FontWeight::NORMAL, ink::BODY)
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .child(said),
                )
        };
        match &w.status {
            Status::Offline => {
                let waiting = w.saved.pending.len();
                let mut said = if self.wardrobe_can_sync() {
                    tr(
                        "You're offline. You can still change what you wear: it saves on this \
                         computer and syncs when you're back online.",
                    )
                } else {
                    tr("The cosmetics catalogue is unavailable. Your local outfit and settings still work.")
                }
                .to_string();
                if waiting > 0 {
                    said = format!(
                        "{said} {}",
                        trf(
                            "Changes waiting to sync: {n}.",
                            &[("n", &waiting.to_string())]
                        )
                    );
                }
                return Some(row(said).child(self.wardrobe_retry(cx)));
            }
            Status::Failed(details) => {
                let copy = details.clone();
                return Some(
                    row(tr(
                        "The Wardrobe didn't load. What you wear still shows in the game: the \
                         launcher kept your last outfit.",
                    )
                    .into())
                    .child(self.wardrobe_retry(cx))
                    .child(
                        button("wardrobe-details", "Copy details", Kind::Ghost, &t).on_click(
                            move |_: &ClickEvent, _, cx| {
                                copy_to_clipboard(cx, gpui::ClipboardItem::new_string(copy.clone()))
                            },
                        ),
                    ),
                );
            }
            Status::Account(e) => return Some(row(e.clone()).child(self.wardrobe_retry(cx))),
            Status::Loading | Status::Ready => {}
        }
        let me = w.saved.me.as_ref()?;
        // Paddle doesn't sell where the player is: the founder set is claimed here.
        if me.claim.here() {
            if !self.shop_verified() {
                return Some(row(tr(
                    "Browse the Founder Set in the Shop. Claiming it needs a verified Minecraft account.",
                ).into()).child(self.shop_link("wardrobe-shop-claim", cx)));
            }
            let claim = button("wardrobe-claim", "Claim for free", Kind::Primary, &t);
            let claim = if w.busy {
                disabled(claim)
            } else {
                claim.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.wardrobe_claim(cx);
                    cx.notify();
                }))
            };
            return Some(
                row(tr(
                    "The shop's payment provider doesn't serve your country, so you can claim \
                     the Founder Set here for free.",
                )
                .into())
                .child(claim),
            );
        }
        // Nothing owned yet: the shop is on the website.
        me.owned.is_empty().then(|| {
            row(tr("You don't own any cosmetics yet.").into())
                .child(self.shop_link("wardrobe-shop-empty", cx))
        })
    }

    fn wardrobe_retry(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let b = button("wardrobe-retry", "Try again", Kind::Secondary, &self.theme);
        if self.wardrobe.as_ref().is_some_and(|w| w.busy) {
            return disabled(b);
        }
        b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.open_wardrobe(cx);
            cx.notify();
        }))
    }

    /// Show my cosmetics (the account's, on the service), and the game's two switches about
    /// other players. Others' cosmetics not chosen yet show as the game shows them: hidden unless
    /// the account `owns` a cosmetic.
    fn wardrobe_switches(&self, visible: bool, owns: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let home = backend::game_home();
        let prefs = Prefs::load(&home);
        let item = |id: &'static str, on: bool, title: &'static str, under: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_1()
                .items_center()
                .gap(px(12.))
                .cursor_pointer()
                .child(switch(format!("{id}-switch"), on, &t))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(ui::text(14., FontWeight::MEDIUM, ink::FULL).child(tr(title)))
                        .child(ui::text(12., FontWeight::NORMAL, ink::NOTE).child(tr(under))),
                )
        };
        let save = |prefs: Prefs| {
            let home = home.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                if let Err(e) = prefs.save(&home) {
                    eprintln!("Horizon: the cosmetics switches are not saved: {e}");
                }
                cx.refresh_windows();
            }
        };
        let hidden = Others::effective(prefs.others, owns) == Others::Hidden;
        glass::plate(radius::PANEL)
            .flex()
            .flex_wrap()
            .gap(px(24.))
            .p(px(16.))
            .child(
                item(
                    "wardrobe-mine",
                    visible,
                    "Show my cosmetics",
                    if self.wardrobe_can_sync() {
                        "Off: everyone sees you without them."
                    } else {
                        "Draw your local outfit on this device."
                    },
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.wardrobe_change(Change::Visible(!visible), cx);
                    cx.notify();
                })),
            )
            .child(
                item(
                    "wardrobe-others",
                    hidden,
                    "Hide other players' cosmetics",
                    "Others look like plain players to you. Also in the game's Horizon settings.",
                )
                .on_click(save(Prefs {
                    others: Some(if hidden {
                        Others::Shown
                    } else {
                        Others::Hidden
                    }),
                    ..prefs
                })),
            )
            .child(
                item(
                    "wardrobe-hide-fx",
                    prefs.hide_fx,
                    "Hide other players' trails and auras",
                    "Off by default. Also in the game's Horizon settings.",
                )
                .on_click(save(Prefs {
                    hide_fx: !prefs.hide_fx,
                    ..prefs
                })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_catalogue_keeps_an_offline_player_local_without_granting_items() {
        let account = local_account("OfflineAlex");
        assert_eq!(local_account("OfflineAlex").uuid, account.uuid);
        assert_ne!(local_account("OtherPlayer").uuid, account.uuid);
        let catalogue: Catalogue = serde_json::from_str(
            r#"{"items":[{"id":"founder_visor","hash":"visor","slot":"head","names":{}}],
                "claim":{"state":"open","items":["founder_visor"],"starts_at":null,
                         "ends_at":null,"open":true}}"#,
        )
        .unwrap();
        let me = local_outfit(&account, Some(&catalogue), false);
        assert_eq!((me.uuid, me.name), (account.uuid, account.name));
        assert_eq!(me.claim.items, ["founder_visor"]);
        assert!(!me.visible);
        assert!(me.owned.is_empty());
        assert!(me.equipped.is_empty());
        assert!(me.purchases.is_empty());
    }

    #[test]
    fn local_microsoft_cosmetics_use_the_games_offline_uuid() {
        let account = account::Account {
            uuid: "msa-offline-example".into(),
            name: "OfflineAlex".into(),
            skin: None,
            cape: None,
            local: None,
        };
        let saved = Saved {
            me: Some(local_outfit(&account, None, true)),
            ..Saved::default()
        };
        let expected = format!(
            "{:032x}",
            horizon_platform::protocol::offline_uuid("OfflineAlex")
        );
        assert_eq!(game_uuid(&account.uuid, &saved), expected);
        assert_eq!(game_uuid(&expected, &saved), expected);
    }

    #[test]
    fn the_stand_in_wears_the_websites_face_and_no_outer_layers() {
        let t = stand_in();
        let at = |x: usize, y: usize| &t.rgba[(y * 64 + x) * 4..][..4];
        // The face's fifth row, "SWESSEWS": skin, then the left eye's white and iris.
        assert_eq!(at(8, 12), &[0xe0, 0xa9, 0x8a, 255]);
        assert_eq!(at(9, 12), &[0xff, 0xff, 0xff, 255]);
        assert_eq!(at(10, 12), &[0x4b, 0x3b, 0xb8, 255]);
        // Hair on top, the shirt's front, a leg's shoe at its foot.
        assert_eq!(at(10, 2), &[0x3a, 0x2a, 0x4f, 255]);
        assert_eq!(at(22, 26), &[0x5b, 0x3f, 0xd6, 255]);
        assert_eq!(at(5, 31), &[0x1a, 0x1a, 0x22, 255]);
        // The hat and jacket layers stay see-through.
        assert_eq!(at(40, 10)[3], 0);
        assert_eq!(at(20, 36)[3], 0);
    }

    #[test]
    fn a_hovered_card_tries_its_item_on_in_its_slot_only() {
        let equipped: std::collections::BTreeMap<String, String> = [
            ("head".to_owned(), "visor".to_owned()),
            ("back".to_owned(), "pack".to_owned()),
        ]
        .into();
        let mut worn = worn_ids(&equipped, None);
        worn.sort();
        assert_eq!(worn, ["pack", "visor"]);
        // Another hat over the head: the visor gives way, the backpack stays.
        let mut tried = worn_ids(&equipped, Some(&("head", Some("crown".to_owned()))));
        tried.sort();
        assert_eq!(tried, ["crown", "pack"]);
        // "Nothing" for the back takes the backpack off.
        assert_eq!(worn_ids(&equipped, Some(&("back", None))), ["visor"]);
        // An empty slot gets the hovered item.
        let mut pet = worn_ids(&equipped, Some(&("shoulder", Some("moth".to_owned()))));
        pet.sort();
        assert_eq!(pet, ["moth", "pack", "visor"]);
    }
}
