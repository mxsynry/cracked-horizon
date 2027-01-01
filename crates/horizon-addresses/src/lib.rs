//! Every built-in address of an outside service vanilla doesn't contact, in one place
//! (docs/layers.md#built-in-addresses). `tools/check_addresses.py` keeps new ones from going
//! anywhere else.
//!
//! This is a Horizon-layer crate: the engine and the platform never depend on it. Platform code
//! that talks to a service gets the address passed in from a Horizon crate.

/// Horizon's official survival server (SMP), offered once at the top of the server list by the
/// game and the launcher (`launcher/links.json` may name another). Its SRV record leads to the
/// port.
pub const OFFICIAL_SERVER: &str = "play.playhorizon.dev";

/// The official server's earlier addresses: the game and the launcher move a server list's
/// entries for them to [`OFFICIAL_SERVER`], once. A move appends the old address here (and to
/// `official_server_previous` in `launcher/links.json`).
pub const OFFICIAL_SERVER_PREVIOUS: &[&str] = &["horizon.bunchy7s.dev"];

/// Afri-Network, a partner server the game added once below the official server (#9299) until
/// the partnership ended: kept so the game can take back out the entry it added.
pub const WITHDRAWN_PARTNER_SERVER: &str = "afri-network.co.za";

/// [`OFFICIAL_SERVER`] with the port its SRV record gives, for askers that don't look SRV up
/// (the telemetry server's status checks).
pub const OFFICIAL_SERVER_STATUS: &str = "play.playhorizon.dev:24454";

/// Horizon's website, where the launcher is downloaded: the game started without its prepared
/// files sends the player there.
pub const WEBSITE: &str = "https://playhorizon.dev";

/// The launcher's download page, named when the game refuses a folder the launcher never
/// registered (a launcher too old to register it).
pub const LAUNCHER_DOWNLOAD: &str = "https://playhorizon.dev/download";

/// Minecraft's product links, offered by the official build's Mods screen.
pub const MINECRAFT_WEBSITE: &str = "https://minecraft.net";
pub const MINECRAFT_ISSUES: &str = "https://bugs.mojang.com";

/// CurseForge's authenticated mod catalog.
pub const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";
pub const CURSEFORGE_WEB_HOSTS: &[&str] = &["curseforge.com", "www.curseforge.com"];

/// The GitHub repository whose main branch is trusted for prebuilt native-mod base commits.
pub const HORIZON_GITHUB_REPO: &str = "horizon-rust/horizon";

pub const OFFLINE_ISSUES: &str = "https://github.com/mxsynry/cracked-horizon/issues";
pub const OFFLINE_README: &str = "https://github.com/mxsynry/cracked-horizon#readme";
pub const MOJANG_PROFILES: &str = "https://api.mojang.com/users/profiles/minecraft/";
pub const MOJANG_PUBLIC_PROFILE: &str =
    "https://sessionserver.mojang.com/session/minecraft/profile/";
pub const XBOX_PROFILE: &str = "https://profile.xboxlive.com";
pub const XBOX_PROFILE_RELYING_PARTY: &str = "http://xboxlive.com";
pub const XBOX_GAMERTAG_SETTINGS: &str = "https://social.xbox.com/changegamertag";
pub const LABY_NAME: &str = "Laby.net";
pub const ELY_AUTH_BASE: &str = "https://authserver.ely.by/auth";
pub const AUTHLIB_INJECTOR: &str = "https://github.com/yushijinhun/authlib-injector/releases/download/v1.2.8/authlib-injector-1.2.8.jar";
pub const TLAUNCHER_HOST: &str = "auth.tlauncher.org";
pub const LABY_USERS: &str = "https://laby.net/api/v2/user/";
pub const ELY_SKINS: &str = "https://skinsystem.ely.by/skins/";
pub const ELY_TEXTURES: &str = "https://skinsystem.ely.by/textures/";
pub const ELY_SKIN_EDITOR: &str = "https://ely.by/skins/add";
pub const SKLAUNCHER_SKINS: &str = "https://skmedix.pl/settings/customization";
pub const XYRIOS_GALLERY: &str = "https://xyrios.com";
pub const XYRIOS_TEXTURES: &str = "https://cdn.xyrios.com";
pub const XYRIOS_SKINS: &str = "https://xyrios.com/minecraft/skins";
pub const XYRIOS_CAPES: &str = "https://xyrios.com/minecraft/capes";
pub const HORIZONX_RELEASES: &str = "https://github.com/SaphirePay/HorizonX/releases";
pub const PAPER_DOWNLOAD_API: &str = "https://fill.papermc.io/v3/projects/paper";
pub const PAPER_DOWNLOADS: &str = "https://fill-data.papermc.io/";
pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const MOJANG_SERVER_DOWNLOADS: &[&str] = &[
    "https://piston-data.mojang.com/",
    "https://launcher.mojang.com/",
    "https://s3.amazonaws.com/Minecraft.Download/",
];
pub const TLAUNCHER_TEXTURES: &str = "https://auth.tlauncher.org/skin/profile/texture/login/";

/// Horizon's license and issue tracker, offered by the official build's Mods screen.
pub const LICENSE: &str = "https://github.com/horizon-rust/horizon/blob/main/LICENSE";
pub const ISSUES: &str = "https://github.com/horizon-rust/horizon/issues";
/// The launcher's README, linked from its settings.
pub const LAUNCHER_README: &str =
    "https://github.com/horizon-rust/horizon/blob/main/launcher/README.md";

/// Initial downloads accepted from a Java modpack manifest.
pub const JAVA_PACK_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

/// Modpack file hosts, including GitHub's release redirects and the loader's Maven repository.
/// The launcher and porting CLI pass this policy to the platform's checked downloader.
pub const MODPACK_DOWNLOAD_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "gitlab.com",
    "maven.neoforged.net",
];

/// The cosmetics service: cosmetics, emotes, "Show me as a Horizon player"
/// (`HORIZON_COSMETICS_API` overrides it).
pub const COSMETICS_API: &str = "https://cosmetics2.playhorizon.dev";

/// The telemetry ingest server (`crates/horizon-telemetry-server`): opt-in telemetry, the
/// "I'm playing" ping, benchmark uploads (`HORIZON_TELEMETRY_URL` overrides it).
pub const TELEMETRY: &str = "https://telemetry.playhorizon.dev";

/// The performance viewer page a saved capture opens in (`HORIZON_PERF_VIEWER` overrides it).
pub const PERF_VIEWER: &str = "https://playhorizon.dev/perf";

/// The capture upload API behind Share (`HORIZON_PERF_CAPTURES` overrides it).
pub const PERF_CAPTURES: &str = "https://playhorizon.dev/api/perf/captures";

/// Public STUN servers for Play with Friends' NAT discovery: two independent operators, so one
/// outage doesn't break discovery (`HORIZON_STUN_SERVERS` overrides them).
pub const STUN_SERVERS: &[&str] = &["stun.cloudflare.com:3478", "stun.l.google.com:19302"];

/// Play with Friends' troubleshooting page, shown to hosts nobody can reach.
pub const FRIENDS_HELP: &str =
    "https://github.com/horizon-rust/horizon/blob/main/docs/play-with-friends.md#troubleshooting";

/// Horizon community invite used by launcher defaults.
pub const COMMUNITY_DISCORD: &str = "https://discord.gg/playhorizon";

/// The sponsoring hosting provider’s referral page.
pub const HOSTING_PARTNER: &str = "https://my.sculkhosting.com/ref/horizon";

/// The official cosmetics shop.
pub const SHOP: &str = "https://playhorizon.dev/shop";

/// The official launcher installer's product home.
pub const LAUNCHER_ABOUT: &str = "https://playhorizon.dev";

/// Cargo's canonical source identity for the crates.io registry.
pub const CARGO_CRATES_IO_SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Where Horizon's signed lists and the files they pin are fetched from, tried in order: URL
/// templates with `{tag}` and `{file}` (`horizon_release_sign::dist::fill`). The lists name their
/// own bases; these are where a client finds the lists.
pub const DIST_BASES: &[&str] = &["https://dl.playhorizon.dev/{tag}/{file}"];

/// The pinned horizon-mixins archive the launcher downloads for `[[native.mixin]]` builds.
pub const HORIZON_MIXINS_SOURCE: &str =
    "https://codeload.github.com/horizon-rust/horizon-mixins/tar.gz";

/// Where the fork publishes each game build's mod SDK (`sdk-<build id>`) and the game releases
/// whose `sdk.json` names their build; a release's tag and file follow. `HORIZON_SDK_BASE`
/// overrides it.
pub const SDK_RELEASES: &str = "https://github.com/horizon-rust/horizon/releases/download";
