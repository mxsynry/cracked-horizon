# Horizon Offline

An unofficial Horizon launcher with offline profiles, built in Rust. Play native Horizon or manage separate Minecraft Java Edition instances from the same launcher.

[Download the launcher](https://github.com/mxsynry/cracked-horizon/releases) · [Build artifacts](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml) · [Horizon upstream](https://github.com/horizon-rust/horizon) · [Credits](CREDITS.md)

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
| Android ARM64 | `Install-Horizon-Android.zip` |
| Starling for Android ARM64 | `Horizon-Starling-Android-arm64.apk` |
| iPhone and iPad ARM64 | `Install-Horizon-iOS.zip` |

On a phone or tablet, [install Horizon Mobile first](#android-iphone-and-ipad). The Vanilla app runs Java Edition.

### Desktop setup

1. Extract the whole archive and open **Horizon Offline.app** on macOS, or run `horizon-launcher` on Linux and `horizon-launcher.exe` on Windows.
2. Choose an offline name in **Settings → Account**, or sign in with Microsoft.
3. Install a Horizon build from **Versions**. **Prepare & Play** uses the pinned Minecraft Java Edition files from your installation and rebuilds outdated prepared resources. You can also create a separate Java Edition instance.

The launcher and game archives contain Horizon code. Preparing a game needs a compatible copy of the Minecraft files.

## Desktop profiles and looks

- Open **Manage accounts** to remove the generated Player profile. Your worlds stay on disk. If you remove your last player, add a name or sign in before playing again.
- Select an offline profile and go to **Wardrobe → Skins and capes**. Choose from 18 skins and 18 capes, import PNGs or search for a public look by name. Minecraft, Ely.by, Laby.net and TLauncher lookups leave your own username unchanged. Laby.net resolves the current public Minecraft profile. The library keeps imported artwork for reuse across profiles.
- Pick a slot in **Wardrobe** to preview and equip local cosmetics. All 48 built-in designs are available offline. **Import local cosmetics…** accepts your own [cosmetic JSON files](docs/cosmetics.md). The bundled game checks for changes every two seconds. Enable **Show my cosmetics** and the single-player cosmetics setting to see your own outfit in a world. Purchases in the public Shop stay with their account.

## Playing with friends

In **Home → Multiplayer → Local friends**, save a name and an optional server address. Use **Join** to connect to that address. This list lives on your device. Saving a name sends no invitation and shares no contact details.

To share an offline skin and cape, use **Wardrobe → Skins and capes → Copy look** and send the code to a friend. They can use **Local friends → Paste look** and launch the [rebuilt Horizon game](#build-from-source) with an offline profile. The game matches the exact spelling and capitalization of your offline name on servers that use standard offline UUIDs. It keeps server-supplied skins. Other clients receive no automatic skin updates. Share a new code after changing your look.

The rebuilt game lets a server decide whether to accept an offline player when it requests encryption. A server that requires a verified session can still decline the connection. Select a signed-in account to play on those servers.

## HorizonX hosting

**HorizonX → Create server** uses the bundled HorizonsX engine on all five desktop targets. Existing local servers using the default engine switch on their next start, restart or update. The launcher keeps the world and settings in the existing server folder and honors a custom `engine.path`.

- To change the TCP port on a local server, edit **Server port**, save and restart the server. **Forward TCP for 1 hour** requests a temporary public mapping from a NAT-PMP router. Share the returned external port, which can differ from the local port. **Stop forwarding** releases the mapping early. A firewall or carrier NAT can still block inbound connections. A Tailscale connection needs no port forwarding.
- To host for offline profiles, enable **Allow offline players**. Use **Local friends → Add to allowlist** on a local server. Offline names can be impersonated, so keep the server on a trusted network.
- Windows x64 and Linux x64 also support the separate [HorizonX companion](https://github.com/SaphirePay/HorizonX/releases) for plugins and Playit. Select it in **HorizonX app → Open installed HorizonX…**. **Refresh server list** shows its local join buttons and Playit addresses.

## Android, iPhone and iPad

Extract the ZIP for your device. It contains two apps. **Open Horizon Mobile first** (`Horizon-Mobile-iOS-unsigned.ipa` or `Horizon-Mobile-Android-arm64.apk`). Install the Vanilla companion alongside it for Java Edition. Sign each IPA before installation. Java on iOS also needs a compatible JIT setup.

- **iOS** — In **Play**, tap the account at the top right, enter a name and choose **Use offline**. Select **Game mode** at the top left. **Library** lists worlds, servers and screenshots.
- **Android** — Select **Offline Players** in the account picker. Open **Play → Game mode** to switch modes.

| Mode | What opens | Your saves |
| --- | --- | --- |
| Horizon | Your usual native profile and add-ons | Existing worlds |
| Clean Horizon | The native engine with add-ons disabled | A separate `clean-horizon` folder |
| Vanilla Java | Your chosen Java release in the Horizon Vanilla companion | A separate folder for each release |

Switching native profiles restarts the Android app. On iOS, close Horizon in the app switcher and reopen it. For Vanilla Java, select a release in Horizon and tap **Play** in the companion. The companion has its own offline accounts for installed versions.

Use **Library** to import worlds, back up profiles and save local friends. The mobile wardrobe includes skins, capes and public texture lookups. Both platforms support gyroscope aiming, and iOS 26 adds Liquid Glass controls. Starling is a separate Android app that opens the same Java companion. [Compare features and see installation steps](docs/mobile-builds.md).

On iPhone and iPad, Horizon Vanilla has a Starling-inspired Play screen. Choose **Play Horizon without JIT** to open the native app. The bundled Java runtime requires JIT when launching Java Edition. [How iOS handles the two engines](docs/mobile-builds.md#ios-and-jit)

## Move clients and servers

[Export an instance or a stopped server](docs/portable-archives.md) as **Horizon (.hfmc)** or **Sunrise (.sfmc)**. Choose **Export** for an instance or **HorizonX → Backups** for a server. Drop the archive on the launcher to restore a separate copy. Client exports also support FolaMC's **.fmcpack** and **.fmczip** formats.

## Horizon Web

Run [Horizon Web](https://github.com/mxsynry/cracked-horizon/actions/workflows/web-build.yml) to build the WebGPU client. Download and extract the **Horizon-Web** artifact, then run the following command from its folder with Python 3.11 or newer.

```sh
python3 launch.py /path/to/prepared-resources
```

[Prepare the game files and start the browser client](docs/horizon-web.md). Horizon Web needs **Minecraft 26.4.1** resources. The desktop engine uses **26.3**. Open [the local launcher](http://127.0.0.1:3000/) in a WebGPU browser such as Chrome 137 or newer and choose a name for solo play.

For a local build, install Rust 1.100.1 with the `wasm32-wasip1-threads` target, Clang, LLVM, Bun 1.3.5, Git and Python 3.11+. Run `python3 packaging/browser/build.py /path/to/new-source-dir dist/Horizon-Web`, then `python3 packaging/browser/verify.py dist/Horizon-Web`. The build fetches [ekaii's browser port](https://forgejo.ekaii.fr/exo/horizon-web) at a pinned revision. It contains no prepared game files.

## Build from source

Run `cargo build --release --locked --manifest-path launcher/Cargo.toml` to build the launcher. The desktop archives from Actions include the matching game and server engine. Install the [platform prerequisites](CONTRIBUTING.md#build-it) first.

[**launcher compile**](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml) builds five desktop packages, two Android launchers, the iOS launcher and both Java companions. A qualifying push to `main` or a `launcher-v*` tag creates or updates a draft after the builds pass. For a manual draft, run on `main` with **Create a draft GitHub release** enabled. Pull requests produce artifacts only.

### Select the desktop game

Install the current compatible standard release or Nightly in **Versions** for its preparer and resources. The packaged launcher uses the game shipped with it for the newest compatible standard installation. Older version pins, imported games, native mod builds and developer checkouts use their own programs. To run the original installed game, set `HORIZON_USE_INSTALLED_GAME=1`.

For a standalone game archive, run [Horizon game build](https://github.com/mxsynry/cracked-horizon/actions/workflows/offline-game-build.yml). Select **Import a game build…** in **Versions**, then choose the imported build for your instance. Only import builds from trusted sources.

[Launcher commands](docs/launcher-commands.md) · [Server hosting](docs/hosting.md) · [Cosmetic JSON format](docs/cosmetics.md) · [Developer docs](docs/README.md)

## Credits and license

Based on Horizon by Ludovic Marie, the Horizon Team, and its contributors. [Project credits](CREDITS.md) cover 11 application sources and one compatibility test source. This fork draws inspiration from FreeSM, Horizon Offline Launcher, Elyhorizon, and Horizon Atlas. [Desktop upstream revision](https://github.com/horizon-rust/horizon/commit/8e1dd4400312fe507c9e9dc9ccc429f1666aac2a) · [Mobile and hosting credits](docs/mobile-builds.md)

Horizon is licensed under the [GNU LGPL v3 or later](LICENSE). Earlier MIT code and dependency notices are preserved in [LICENSES](LICENSES) and [Third Party Notices](THIRD_PARTY_NOTICES.md). This project is unaffiliated with Mojang and Microsoft.
