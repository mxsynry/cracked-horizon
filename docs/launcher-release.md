## Horizon Offline 0.7.8

- **Servers → Host → Java Edition** creates portable Vanilla, Fabric, Paper and local JAR servers in the launcher. Set player access, TCP port and memory, start and stop the server, and send commands from its console. Back up a stopped server and restore the archive as a separate copy. [Java hosting](hosting.md#java-edition-hosting-in-the-launcher)
- **Library → Versions** links directly to compatible files that authors distribute only on CurseForge's website. Minecraft and loader catalogs have retry buttons.
- The Java runtime picker can rescan the computer or select a Java folder directly. It shows which runtime is selected and which version is installing.
- Accounts distinguish Xbox-only profiles from expired Microsoft sessions. Appearance reports when a skin or cape was applied even if its extra copy in Saved looks could not be saved.

- Set up Microsoft sign-in on desktop under **Settings → Accounts** with an approved Application
  (client) ID. Desktop and native iOS builds can also receive the ID from **launcher compile**.

### Phones and tablets

- Horizon Vanilla on iPhone and iPad opens to a Starling-inspired Play screen with release selection, accounts, library and settings. The launcher opens without JIT. Its Java runtime needs JIT to play. **Play Horizon without JIT** opens the native app.
- Native iOS builds assemble the reviewed port from official Horizon source and the port carried in this repository.
- Open **Play → Game mode** to choose a native profile or a Java release. **Install-Horizon-iOS.zip** and **Install-Horizon-Android.zip** contain Horizon Mobile and the Vanilla Java companion. Starling can open the same Android companion.
- Use **Library** to import worlds and compatible client archives into a separate profile. Back up worlds, player records and settings in **.hfmc** or **.sfmc** format. Add local friends by name and save a server address for quick joining.
- Manage saved offline names in **Accounts**. The mobile wardrobe includes 36 skins and capes, PNG imports, and public lookups from Minecraft, Ely.by, Laby.net and TLauncher. iPhone and iPad also support importing add-ons from Files.
- Android checks package identity, signing compatibility and version before opening an APK update. Starling checks Horizon Offline’s releases for its own ARM64 APK. Android shows which motion sensor it can use. Liquid Glass is available on iOS 26.

### Desktop and hosting

- Java instances can browse Modrinth or CurseForge for mods, modpacks, resource packs and shaders. Open a project's **Versions** tab to select a compatible file and install its required dependencies. Fabric, Forge, NeoForge and Quilt have separate compatibility checks. Set your CurseForge developer key under **Settings → Network**.
- Select releases, snapshots, alpha, beta, or the full Mojang catalog when creating a Java instance. Import a downloaded Modrinth or CurseForge modpack as a separate Java instance with its pinned versions.
- **Settings → Game → Java runtimes** detects installed Java and can download Mojang runtimes. The instance's **Launch** tab picks a runtime, sets memory and passes JVM arguments. The launcher repairs missing Java game and loader files at launch.
- **Performance mode** defaults on below Windows 10 build 19045. It uses solid panels, a shorter Play header, and a flat backdrop. The launcher still needs a supported Windows runtime and graphics driver.
- Sign in with an Xbox profile for local play. Horizon displays your gamertag and keeps your skin and cape choices with the account. Import PNGs, use public skin services, or exchange a `.horizonlook` file.
- Open **Settings → Accounts → Appearance** to upload and reset your Minecraft skin and to browse, equip or hide capes from your Minecraft.net collection. **Change name · Experimental** supports local player names and Minecraft profile renames.
- **Host nickname · Experimental** changes the display name on Horizon hosts that allow guests. Open **Servers → Host → Horizon → Settings → Player access** to select **Verified + guests**.
- **Join** on the official Horizon server's launcher entry installs and prepares the current signed Horizon build in a separate instance. The official Nightly targets Minecraft 26.4.1.
- Desktop packages now include the game built with the launcher. Select the newest compatible standard installation in **Versions** to use it. Older pins, imports and native mod builds keep their own programs.
- The game refreshes equipped local cosmetics while you play. Single-player cosmetics are on by default for new settings. The game respects an existing choice to hide them.
- Offline profiles can negotiate encryption with servers that accept guests. The server still decides who can join.
- Export Horizon or Sunrise client and server data as `.hfmc` or `.sfmc`. Drop an archive on the desktop launcher to restore a new copy. Client packs also support `.fmcpack` and `.fmczip`. [Format and compatibility](https://github.com/mxsynry/cracked-horizon/blob/main/docs/portable-archives.md)
- **HorizonX 0.3.10** runs the dedicated engine on Windows x64 and ARM64, Intel and Apple Silicon Macs, and Linux x64. The server panel can save a new TCP port, request a one-hour NAT-PMP mapping and release it early. Tailscale detection also checks for an active address.
- **Starling for Android** adds a separate ARM64 app with touch controls, a mod catalog and performance tools. Install it alongside Horizon Mobile to keep separate profiles.
- Android adds motion sensor fallbacks. iOS adds gyroscope aiming, sensitivity controls and native Liquid Glass on iOS 26.
- Native Android, Starling and iOS can join Horizon 26.3 hosts that allow guests. The Java companion's version picker includes Minecraft 26.4.1.

### Browser

The separate [Horizon Web workflow](https://github.com/mxsynry/cracked-horizon/actions/workflows/web-build.yml) builds a local WebGPU launcher for solo play with prepared 26.4.1 files. [Setup and source credits](https://github.com/mxsynry/cracked-horizon/blob/main/README.md#horizon-web)

## Downloads

Extract the entire desktop archive so the launcher can find its game and server engine. For Starling alone, install `Horizon-Starling-Android-arm64.apk`.

The release includes `SHA256SUMS` and a build information archive for each mobile app. See [Mobile installation and sources](https://github.com/mxsynry/cracked-horizon/blob/main/docs/mobile-builds.md).

Run **launcher compile** to build desktop and mobile packages. A push to `main` or a matching version tag such as `launcher-v0.7.8` publishes a new version after every required package passes and the workflow verifies its checksums. Use **Run workflow** on `main` to prepare a draft.
