# Horizon Offline

An unofficial Horizon launcher with offline profiles, built in Rust. Play native Horizon or manage separate Minecraft Java Edition instances from the same launcher.

[Download the launcher](https://github.com/mxsynry/cracked-horizon/releases) · [Build artifacts](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml) · [Horizon upstream](https://github.com/horizon-rust/horizon)

![A Horizon world viewed from a lookout](docs/media/readme/hero-lookout.webp)

## Get started

Choose the archive for your system from [Releases](https://github.com/mxsynry/cracked-horizon/releases).

| Platform | Download |
| --- | --- |
| Apple Silicon | `Horizon-Offline-macOS-AppleSilicon.zip` |
| Intel Mac | `Horizon-Offline-macOS-Intel.zip` |
| Windows x64 | `Horizon-Offline-windows-x64.zip` |
| Windows ARM64 | `Horizon-Offline-windows-arm64.zip` |
| Linux x64 | `Horizon-Offline-linux-x64.tar.gz` |
| Android ARM64 | `Horizon-Mobile-Android-arm64.apk` |
| iPhone and iPad ARM64 | `Horizon-Mobile-iOS-unsigned.ipa` |

1. On desktop, extract the whole archive and open **Horizon Offline.app** on macOS, or run `horizon-launcher` on Linux and `horizon-launcher.exe` on Windows.
2. Choose an offline name in **Settings → Account**, or sign in with Microsoft.
3. Install a Horizon build from **Versions**. **Prepare & Play** uses the pinned Minecraft Java Edition files from your installation and rebuilds outdated prepared resources. You can also create a separate Java Edition instance.

The launcher and game archives contain Horizon code. Preparing a game needs a compatible copy of the Minecraft files.

## Offline profiles and looks

- Open **Manage accounts** to remove the generated Player profile. Your worlds stay on disk. If you remove your last player, add a name or sign in before playing again.
- Select an offline profile and go to **Wardrobe → Skins and capes**. Choose from 18 skins and 18 capes, import PNGs or search for a public look by name. Minecraft, Ely.by, Laby.net and TLauncher lookups leave your own username unchanged. Laby.net resolves the current public Minecraft profile. The library keeps imported artwork for reuse across profiles.
- Pick a slot in **Wardrobe** to preview and equip local cosmetics. All 48 built-in designs are available offline. **Import local cosmetics…** accepts your own [cosmetic JSON files](docs/cosmetics.md). Launch the game again to wear your changes. Purchases in the public Shop stay with their account.

## Playing with friends

In **Home → Multiplayer → Local friends**, save a name and an optional server address. Use **Join** to connect to that address. This list lives on your device. Saving a name sends no invitation and shares no contact details.

To share an offline skin and cape, use **Wardrobe → Skins and capes → Copy look** and send the code to a friend. They can use **Local friends → Paste look** and launch the [rebuilt Horizon game](#build-from-source) with an offline profile. The game matches the exact spelling and capitalization of your offline name on servers that use standard offline UUIDs. It keeps server-supplied skins. Other clients receive no automatic skin updates. Share a new code after changing your look.

The rebuilt game lets a server decide whether to accept an offline player when it requests encryption. A server that requires a verified session can still decline the connection. Select a signed-in account to play on those servers.

## HorizonX hosting

On Windows x64 and Linux x64, **HorizonX → Create server** uses the bundled HorizonsX engine. Existing local servers using the default engine switch on their next start, restart or update. The launcher keeps each server's settings and world in its existing folder. Custom `engine.path` settings take precedence. macOS and Windows ARM64 use the Horizon engine.

- To host for offline profiles, enable **Allow offline players**. Use **Local friends → Add to allowlist** on a local server. Offline names can be impersonated, so keep the server on a trusted network.
- If the engine is missing, choose **Install engine…** and select the extracted [HorizonX 0.3.5 release](https://github.com/SaphirePay/HorizonX/releases). The launcher verifies the engine before installing it.
- For plugins and Playit tools, use **HorizonX app → Open installed HorizonX…** to choose the extracted companion. **Refresh server list** shows its local join buttons and Playit addresses.

## Android, iPhone and iPad

The APK and unsigned IPA use Horizon’s native engine for Minecraft 26.3. Sign the IPA before installing it. In **Play → Vanilla**, choose how to play.

| Mode | What opens | Your saves |
| --- | --- | --- |
| Horizon | Your usual native profile and add-ons | Existing worlds |
| Clean Horizon | The native engine with add-ons disabled | A separate `clean-horizon` folder |
| Vanilla Java | Your chosen Java release in the Amethyst companion | A separate folder for each release |

Switching native profiles restarts the Android app. On iOS, close the app in the app switcher and reopen it. For Vanilla Java, install the matching [Android or iOS companion](https://github.com/mxsynry/cracked-horizon/actions/workflows/vanilla-mobile.yml), select a release, then tap **Play** in Amethyst. An existing Amethyst installation lets you choose the release there manually. Java on iOS requires a compatible JIT setup. [Mobile installation, build steps and source revisions](docs/mobile-builds.md)

## Build from source

Run `cargo build --release --locked --manifest-path launcher/Cargo.toml` to build the launcher. The desktop archives from Actions include the server engine on supported platforms. Install the [platform prerequisites](CONTRIBUTING.md#build-it) first.

**launcher compile** builds all five desktop targets plus Android and iOS. A qualifying push to `main` or a `launcher-v*` tag creates or updates a draft release after all seven builds pass. You can also run the workflow manually on `main` with **Create a draft GitHub release** enabled. [Launcher compile](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml)

### Install the native game changes on desktop

The launcher and the game are separate downloads. Encrypted guest logins and shared friend looks need the game from this fork.

1. Run [Horizon game build](https://github.com/mxsynry/cracked-horizon/actions/workflows/offline-game-build.yml) on the same revision as the launcher. Choose your desktop platform and download its `Horizon-Offline-Game` artifact. The inner archive includes `SOURCE-COMMIT` with the Git revision.
2. In **Versions**, install and select the current compatible official Nightly for its preparer and resources.
3. Choose **Import a game build…** and select the downloaded game archive. The launcher accepts the outer Actions ZIP. Only import builds from trusted sources.
4. Select the **Imported** build for the instance you play. An instance pinned to the official Nightly continues to run the official game.

[Launcher commands](docs/launcher-commands.md) · [Server hosting](docs/hosting.md) · [Cosmetic JSON format](docs/cosmetics.md) · [Developer docs](docs/README.md)

## Credits and license

Based on Horizon by Ludovic Marie, the Horizon Team, and its contributors. This fork draws inspiration from FreeSM, Horizon Offline Launcher, Elyhorizon, and Horizon Atlas. [Desktop upstream revision](https://github.com/horizon-rust/horizon/commit/8e1dd4400312fe507c9e9dc9ccc429f1666aac2a) · [Mobile and hosting credits](docs/mobile-builds.md)

Horizon is licensed under the [GNU LGPL v3 or later](LICENSE). Earlier MIT code and dependency notices are preserved in [LICENSES](LICENSES) and [Third Party Notices](THIRD_PARTY_NOTICES.md). This project is unaffiliated with Mojang and Microsoft.
