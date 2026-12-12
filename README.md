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

## Offline skins, cosmetics, and servers

- Open the pencil button beside your offline profile. Pick Minecraft, Ely.by, or TLauncher and enter the username that has the desired public skin. Your local name stays the same. Imported PNGs are saved for offline use. The panel also links to Ely.by's editor and SKlauncher's skin tools.
- Import your own cosmetic JSON files in **Wardrobe → Import local cosmetics**. The preview and the rebuilt Horizon game use the outfit for that offline player. Reimport a slot to change the item. Use **Open local cosmetics folder** to remove an item. Public Shop previews are available to every profile.
- In **Servers**, turn on **Allow offline players**. Keep the whitelist enabled for a private server. Players joining servers with account checks enabled need a valid Minecraft session.

## HorizonX hosting

On Windows and Linux x64, **Servers → Create server** uses the bundled HorizonsX engine. Existing local servers that use the default engine switch on their next start, restart, or update. The launcher keeps each server's settings and world in its existing folder. Custom `engine.path` settings take precedence. macOS and Windows ARM64 use the Horizon engine.

For HorizonX's plugin manager and Playit tools, go to **Servers → Open installed HorizonX…** and select the full companion archive after extracting it. **Refresh server list** shows the companion's local join buttons and Playit addresses. [HorizonX releases](https://github.com/SaphirePay/HorizonX/releases)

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

The [Horizon game build workflow](https://github.com/mxsynry/cracked-horizon/actions/workflows/offline-game-build.yml) builds the game itself for a selected platform. Install the current official Nightly in Versions first, then import this workflow's game archive using **Import a game build** in Versions. The import uses that Nightly's preparer and installs the rebuilt game as its own version. Use the game archive from your own build or a source you trust.

[Launcher commands](docs/launcher-commands.md) · [Server hosting](docs/hosting.md) · [Cosmetic JSON format](docs/cosmetics.md) · [Developer docs](docs/README.md)

## Credits and license

Based on Horizon by Ludovic Marie, the Horizon Team, and its contributors. This fork draws inspiration from FreeSM, Horizon Offline Launcher, Elyhorizon, and Horizon Atlas. [Desktop upstream revision](https://github.com/horizon-rust/horizon/commit/8e1dd4400312fe507c9e9dc9ccc429f1666aac2a) · [Mobile and hosting credits](docs/mobile-builds.md)

Horizon is licensed under the [GNU LGPL v3 or later](LICENSE). Earlier MIT code and dependency notices are preserved in [LICENSES](LICENSES) and [Third Party Notices](THIRD_PARTY_NOTICES.md). This project is unaffiliated with Mojang and Microsoft.
