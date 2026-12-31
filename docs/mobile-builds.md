# Mobile builds and hosting sources

[**launcher compile**](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml) packages Horizon Mobile for Android and iOS, Starling for Android and both Java companions. Each app has its own build information archive with source pins, patches and notices. The release includes a shared `SHA256SUMS` file.

## Build just the mobile apps

Open [Horizon mobile build](https://github.com/mxsynry/cracked-horizon/actions/workflows/mobile-build.yml), select **Run workflow** on `main`, and choose `both`, `android`, `ios` or `starling`. Android includes Starling. Choose `starling` to build only that APK. Leave **Also build the Vanilla Java companions** checked for the complete set. With companions enabled, download **Install-Horizon-iOS.zip** or **Install-Horizon-Android.zip** from the run summary. Each ZIP contains the two apps, both build information archives and checksums. The individual app artifacts remain available for updates. An artifact marked **Companion-only** contains just the Java app. This workflow runs independently of the desktop jobs and leaves releases unchanged.

| Device | Native launcher | Optional Java companion |
| --- | --- | --- |
| Android ARM64 | `Horizon-Mobile-Android-arm64.apk` | `Horizon-Vanilla-Android.apk` |
| Android ARM64, Starling | `Horizon-Starling-Android-arm64.apk` | `Horizon-Vanilla-Android.apk` |
| iPhone or iPad | `Horizon-Mobile-iOS-unsigned.ipa` | `Horizon-Vanilla-iOS.ipa` |

Extract the ZIP. Install **Horizon Mobile** first. Add the Vanilla app if you want Java Edition. Sign both IPAs for the device and keep the companion’s URL scheme. Use the same signing identity for future updates to retain app data. Back up worlds before uninstalling any app.

Set the repository variable `HORIZON_MSA_CLIENT_ID` to configure Microsoft sign-in for the native iOS launcher. A manual run can supply **Approved Microsoft Application (client) ID for native iOS**. This input takes precedence over the repository variable. Without an ID the IPA supports offline profiles. [Microsoft app registration](microsoft-account.md#register-a-public-client-for-your-distribution)

## Start without a Microsoft account

- On iOS, open Horizon Mobile, tap the profile in the upper right of **Play**, enter a player name and tap **Use offline**. Switch between saved names by tapping one. Swipe to remove a name. Worlds stay in the game folder. The regular and clean profiles keep separate lists of names. Use **Import prepared Horizon ZIP** on Play for compatible prepared game files.
- On Android, choose **Offline Players** in the account picker and save a player name.
- In the Vanilla app, choose **Add offline player** on iOS or **Offline player** on Android. Use 3–16 letters, digits or underscores. Offline play needs the selected Java version, libraries, assets and a compatible runtime installed. A new installation can still require a connection and an account with access to the game.

The install ZIP contains the apps. A prepared game ZIP contains data for the native engine. Keep these files separate.

## Choose a mode

In Horizon Mobile, open **Play → Game mode** on Horizon Mobile or Starling. The menu is available before the native game files are installed.

- **Horizon** opens the normal native profile. **Clean Horizon** uses its own options and worlds under `clean-horizon`, skips installed mods and starts without external shader or resource packs. Native profiles share the base game files. Keep the normal profile for modded worlds. Android restarts when switching. On iOS close the app from the app switcher and reopen it after selecting a different profile. To cancel a pending switch, select the current profile again.
- **Vanilla Java** shows a list of official releases. Selecting one opens the companion and selects a matching unmodded profile. Check the selected version and tap **Play** there. The first run may need a network connection, game files, an account and a compatible Java runtime. Compatibility depends on the phone, renderer and version. The release picker records successful handoffs on iOS.
- If the iPhone or iPad is missing the companion, install **Horizon Vanilla** from the iOS package and select the release again. The launchers manage accounts separately. The handoff sends only the release ID. Use Library to move native worlds or back up a profile.

## iOS and JIT

**Horizon** and **Clean Horizon** run the native Rust engine compiled into the IPA. Choose either profile for gameplay without a Java VM or JIT. Horizon Vanilla's launcher, accounts and version library also open without JIT. Use **Play Horizon without JIT** to switch to the native app.

The Java companion uses OpenJDK HotSpot. HotSpot generates interpreter stubs at startup even when `-Xint` disables Java method compilation. Java Edition would need an interpreter-only iOS runtime, such as a port of OpenJDK Zero, plus compatible JNI and graphics libraries. Test that combination on a signed iPhone or iPad before using it for gameplay. [OpenJDK template interpreter](https://github.com/openjdk/jdk/blob/master/src/hotspot/share/interpreter/templateInterpreter.cpp)

### Build the Java companions separately

[Vanilla Java companions](https://github.com/mxsynry/cracked-horizon/actions/workflows/vanilla-mobile.yml) runs as part of the launcher build and accepts manual builds. GitHub requires sign-in to download Actions artifacts.

The companions build against the AngelAuraMC source revisions referenced by [Amethyst Offline](https://github.com/DumDum192/Amethyst-Offline/tree/d915ec3d59c4937b0a0407ca1c31d420697a7012). Horizon Vanilla for iOS builds its Play screen from [sources in this repository](../mobile/vanilla/ios), with the upstream Java runtime bridge, profile tools, and Mach header and linker fixes. Both companions offer local profiles and Microsoft sign-in.

| Source | License | Build |
| --- | --- | --- |
| [Amethyst Android](https://github.com/AngelAuraMC/Amethyst-Android/tree/9423d6054115767b56de7ed0b83ed18fc1eba3c2) | LGPLv3 | Android SDK 37, NDK 27.3, Java 8 for runtime packaging, Java 21 and Gradle 9.6.1 for the app |
| [Amethyst iOS](https://github.com/AngelAuraMC/Amethyst-iOS/tree/f98c4133c72d39e06ceac42b57cc4477c52105fc) | GPLv3 | macOS 26, Xcode, Java 8, GNU Make and ldid |

The receiving apps accept only `horizonvanilla://play/<release>` entries from [the shared list](../mobile/vanilla/releases.txt). Each profile uses `horizon-vanilla-<release>` in the Java companion. The iOS link selects the version and returns to **Play**. Tap **Play** to start the game. To update the catalog, check each ID against [Mojang’s release manifest](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) and rebuild the launcher and companion together. The companion APK includes a Java 8 runtime built from [OpenJDK releases](https://github.com/AngelAuraMC/angelauramc-openjdk-build/releases/tag/download_jre8). The IPA includes the Java runtimes packaged by the iOS bridge.

## How mobile compares with desktop

| Feature | Desktop | Horizon Mobile for iOS | Horizon Mobile for Android and Starling |
| --- | --- | --- | --- |
| Native game | Managed builds and instances | Horizon and Clean Horizon | Horizon and Clean Horizon in Horizon Mobile, Horizon profiles in Starling |
| Java Edition | Built-in instance and Java manager | Release picker opens the iOS companion with its own profiles and runtimes | Release picker opens the Android companion with its own profiles, Java runtime manager and modpack tools |
| Local accounts and appearance | Saved profiles, wardrobe and cosmetic effects | Saved profiles, PNG skins and capes, public texture lookup and local catalog | Saved profiles, PNG skins and capes, public texture lookup and local catalog |
| Worlds and multiplayer | Local worlds, saved servers, local friends and HorizonX hosting | Library with worlds, servers, local friends, backups and screenshots | Game world and server menus plus Library for local friends, backups and file management |
| Add-ons | Mod, pack and shader tools | Modrinth catalog and local file import | Native mod, resource pack and shader catalogs |
| Input | Keyboard, mouse and controller | Touch layout, haptics, gyroscope and Liquid Glass on iOS 26 | Touch layouts, controller support and motion sensor diagnostics |

**Library** imports compatible world ZIPs, native instances and portable archives into a separate profile. Choose **Back up profile** to write a Horizon **.hfmc** or Sunrise **.sfmc** archive. It includes worlds, player records, packs and profile settings. A mobile backup leaves credentials and executable mods with the installation. Java modpacks and HorizonX server backups open in their respective apps.

Save friends by name with an optional server address. Select a friend with an address to join through the normal server connection. Friends are stored per game profile. The server decides whether guests can join.

Use **Skins and capes** on iOS or **Wardrobe** on Android to equip a catalog image, import a PNG or look up a public appearance from Minecraft, Ely.by, Laby.net, or TLauncher. Your launcher and local game use the selection. Other players see the textures available to their own client or server. On iOS, **Show public Minecraft heads** also lets Mojang lookups fill in launcher portraits for names without a local skin.

Native instance archives let you share worlds among mobile apps and desktop. The Java companion uses its own version-specific folders. Desktop runs HorizonX hosting and the full desktop effects catalog.

## Controls and compatibility

Enable **Gyroscope aiming** in the iOS touch settings and adjust sensitivity there. iOS uses Core Motion and can fall back to raw gyroscope readings. The iOS launcher and in-game controls use the system's Liquid Glass effects on iOS 26 where available. The game keeps its original controls when Reduce Transparency is enabled.

Android prefers the calibrated gyroscope. It can also use a bias-corrected uncalibrated gyroscope or a rotation vector on supported devices. Neither platform can provide motion input on hardware without a compatible sensor.

## Join or host a world

Horizon Mobile for Android, Starling and the native iOS/iPadOS app join compatible Horizon 26.3 servers. On a Horizon host with guest access enabled, an offline profile joins as a guest. A verified Minecraft account keeps its profile. The separate Vanilla Java companion offers 26.4.1 for servers that accept that Java release.

To host from a phone, open a single-player world and share it to LAN from the pause menu. Keep the game running and give players on the same network your device's local address and the port shown in the game. On iOS, allow **Local Network** access when prompted. Use the address and port directly if the world does not appear in the multiplayer list.

Dedicated Horizon and HorizonX hosting runs on desktop. The phone apps host LAN worlds while the game is open. iOS can suspend the game in the background. Android can also stop the app when it is no longer in use.

## Starling for Android

The ARM64 app uses Horizon [`0dcc114b`](https://github.com/horizon-rust/horizon/commit/0dcc114b8d4c29d5f7a3ce398f6ee67eabe93674) and selected [MIT-licensed Starling sources](https://github.com/starling-client/starling/tree/97dd36553a67cbd7af3038603464f7725b9efaa0). The build checks the source files against the pinned Git tree and applies the [engine patch](../mobile/starling/engine.patch). See the [file list](../mobile/starling/files.json) and [notices](../mobile/licenses/Starling-NOTICES.md).

The app uses `dev.horizonoffline.starling` and its own `HorizonStarling` folder. The APK includes the Horizon WebAssembly standard library for compatible mods. Java Edition mod jars require a Java runtime and a compatible loader. Native libraries must match the engine and device ABI.

## Source revisions

The table compares the reviewed mobile branches to the upstream revision used during the mobile review, `35b7fc87`, using GitHub's comparison API. A dash means GitHub could not compare the two histories. [Horizon upstream](https://github.com/horizon-rust/horizon/commit/35b7fc87da9f7b794d714b1be8f3a265620a6199)

| Project | Ahead | Behind | Integration |
| --- | ---: | ---: | --- |
| [Horizon Android](https://github.com/GoyDevv/Horizon-Android/tree/5ad955a955f3c8ab63da3b7e0cbd26924f38e964) | — | — | Android build base. It already includes support for GPUs with four shader bind groups. |
| [JuanLuci's Starling Android](https://github.com/JuanLuci/starling/tree/7c38f33) | 366 | 35,558 | Adapted the fallback for shader packs that load zero passes. |
| [Starling](https://github.com/starling-client/starling/tree/f7104d9) | 927 | 4,278 | Reviewed its native mod build changes and current license. The separate Starling APK uses the earlier MIT revision listed above. |
| [Horizon for iOS](https://github.com/Kelly-Inc/horizon-ios/tree/cd2fbebaac98c43dcaa9492e139bc787617895ff) | 348 | 2,430 | The native port supplies ProMotion support and the iOS system DNS resolver. The build applies the port carried here to official Horizon. |
| [Cheezer's Horizon Mobile](https://github.com/CheezerOrg/horizon-mobile/tree/1257f1a) | 29 | 23,326 | Ported the game window's status bar and home indicator settings. |
| [Horizon Pocket Edition](https://github.com/shopifygav222/horizon-pocket-edition-ios/tree/918e42f) | — | — | Reviewed its touch art and frame pacing. The iOS build uses its base port's touch renderer and vanilla widget art. |
| [Horizon Duo](https://github.com/woke/horizon-duo/tree/ios-iphone-duo) | 104 | 48,263 | Reviewed as an iOS alternative. The iOS job uses the packaging and audit from Horizon for iOS. |

The Android and iOS input patches also carry the desktop Toggle Sprint fix. The native iOS job checks out [official Horizon](https://github.com/horizon-rust/horizon/tree/f644096b6fb423417665efbf1c46b5e53a1a6233), restores the reviewed iOS port, and verifies its Git tree before applying distribution changes. Each build information archive records the distribution commit and includes the sources, patches and notices needed to reproduce that stage. [Mobile source pins](../mobile/sources.json)

Horizon Mobile Android uses its existing development package ID. Starling and the Java companion have their own IDs. Set `ANDROID_DEV_KEYSTORE_BASE64` to a persistent debug keystore with the `androiddebugkey` alias and `android` passwords to sign successive APKs with the same identity. GitHub generates a temporary identity when the secret is empty. If Android reports a signing mismatch, export a profile backup from the existing app and keep it in Files before changing installations. The iOS IPA needs signing with an Apple provisioning profile for device installation.

## HorizonsX server engine

All five desktop packages include HorizonsX 0.3.10 for Minecraft 26.3. Windows x64 and Linux x64 use the pinned, checksum-verified binaries. Both Macs and Windows ARM64 compile the engine from the pinned source and embed its digest in the launcher. Packaging checks the architecture and startup API. The Horizon supervisor manages server settings and backups. Mobile packages omit the dedicated engine. [HorizonsX engine source](https://github.com/SaphirePay/HorizonX/tree/06c32e480571f14bd74f94ed6166b79370a595a1/horizonsx)
