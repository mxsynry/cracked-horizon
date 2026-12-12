# Mobile builds and hosting sources

**launcher compile** builds the Android ARM64 APK and unsigned iPhone and iPad IPA alongside the desktop archives. Each mobile job checks out its pinned source, applies the patches under `mobile/`, compiles the app and runs the port's package audit. The release includes the two apps, their build information and a shared `SHA256SUMS` file. [Launcher compile](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml)

## Build just the mobile apps

Open [Horizon mobile build](https://github.com/mxsynry/cracked-horizon/actions/workflows/mobile-build.yml), select **Run workflow** on `main`, and choose `both`, `android` or `ios`. Leave **Also build the Vanilla Java companions** checked for the complete set. Each successful job uploads a separate artifact. This workflow runs independently of the desktop jobs and leaves releases unchanged.

| Device | Native launcher | Optional Java companion |
| --- | --- | --- |
| Android ARM64 | `Horizon-Mobile-Android-arm64.apk` | `Horizon-Vanilla-Android.apk` |
| iPhone or iPad | `Horizon-Mobile-iOS-unsigned.ipa` | `Horizon-Vanilla-iOS.ipa` |

Download and unzip the artifacts for your device. Install the two apps side by side. Sign both IPAs for the device and keep the companion’s URL scheme. Use the same signing identity for future updates to retain app data. Back up worlds before uninstalling any app.

Set the repository variable `HORIZON_MSA_CLIENT_ID` to configure Microsoft sign-in for the iOS launcher. The IPA builds with sign-in unconfigured when the variable is empty.

## Choose a mode

Open **Play → Vanilla**. The menu is accessible before the native game files are installed.

- **Horizon** opens the normal native profile. **Clean Horizon** uses its own options and worlds under `clean-horizon`, skips installed mods and starts without external shader or resource packs. Native profiles share the base game files. Keep the normal profile for modded worlds. Android restarts when switching. On iOS close the app from the app switcher and reopen it after selecting a different profile. To cancel a pending switch, select the current profile again.
- **Vanilla Java** shows a list of official releases. Selecting one opens the companion and selects a matching unmodded profile. Check the selected version and tap **Play** there. The first run may need a network connection, game files, an account and a compatible Java runtime. On iOS the Java runtime also needs JIT support. Compatibility depends on the phone, renderer and version. The release picker records the last selection.
- If the companion is missing, choose the download button or open an installed Amethyst and select the release there yourself. Stock Amethyst and Amethyst Offline do not read the release ID. The two launchers manage accounts separately. Horizon sends only the release ID. It never exports worlds or session credentials.

### Build the Java companions separately

[Vanilla Java companions](https://github.com/mxsynry/cracked-horizon/actions/workflows/vanilla-mobile.yml) runs on changes to the companion sources and release catalog on `main`. It also accepts manual builds. Its artifacts are independent of the seven native and desktop builds. GitHub requires sign-in to download Actions artifacts.

Both companions use the AngelAuraMC source revisions referenced by [Amethyst Offline](https://github.com/DumDum192/Amethyst-Offline/tree/d915ec3d59c4937b0a0407ca1c31d420697a7012). The iOS build includes its Mach header and linker fixes. The upstream Amethyst account and installation flows are preserved.

| Source | License | Build |
| --- | --- | --- |
| [Amethyst Android](https://github.com/AngelAuraMC/Amethyst-Android/tree/9423d6054115767b56de7ed0b83ed18fc1eba3c2) | LGPLv3 | Android SDK 37, NDK 27.3, Java 8 for runtime packaging, Java 21 and Gradle 9.6.1 for the app |
| [Amethyst iOS](https://github.com/AngelAuraMC/Amethyst-iOS/tree/f98c4133c72d39e06ceac42b57cc4477c52105fc) | GPLv3 | macOS 26, Xcode, Java 8, GNU Make and ldid |

The receiving apps accept only `horizonvanilla://play/<release>` entries from [the shared list](../mobile/vanilla/releases.txt). Each profile uses `horizon-vanilla-<release>` inside Amethyst. The picker never executes a command or starts a game from an incoming URL. To update the catalog, check each ID against [Mojang’s release manifest](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) and rebuild the launcher and companion together. The companion APK includes a Java 8 runtime built from [OpenJDK releases](https://github.com/AngelAuraMC/angelauramc-openjdk-build/releases/tag/download_jre8). The IPA includes Amethyst’s Java runtimes.

## Source revisions

The table compares the reviewed mobile branches to the upstream revision used during the mobile review, `35b7fc87`, using GitHub's comparison API. A dash means GitHub could not compare the two histories. [Horizon upstream](https://github.com/horizon-rust/horizon/commit/35b7fc87da9f7b794d714b1be8f3a265620a6199)

| Project | Ahead | Behind | Integration |
| --- | ---: | ---: | --- |
| [Horizon Android](https://github.com/GoyDevv/Horizon-Android/tree/5ad955a955f3c8ab63da3b7e0cbd26924f38e964) | — | — | Android build base. It already includes support for GPUs with four shader bind groups. |
| [JuanLuci's Starling Android](https://github.com/JuanLuci/starling/tree/7c38f33) | 366 | 35,558 | Adapted the fallback for shader packs that load zero passes. |
| [Starling](https://github.com/starling-client/starling/tree/f7104d9) | 927 | 4,278 | Reviewed its native mod build changes and current license. The Android build uses the Horizon Android mod loader. |
| [Horizon for iOS](https://github.com/Kelly-Inc/horizon-ios/tree/cd2fbebaac98c43dcaa9492e139bc787617895ff) | 348 | 2,430 | iOS build base. It already includes ProMotion support and the iOS system DNS resolver. |
| [Cheezer's Horizon Mobile](https://github.com/CheezerOrg/horizon-mobile/tree/1257f1a) | 29 | 23,326 | Ported the game window's status bar and home indicator settings. |
| [Horizon Pocket Edition](https://github.com/shopifygav222/horizon-pocket-edition-ios/tree/918e42f) | — | — | Reviewed its touch art and frame pacing. The iOS build uses its base port's touch renderer and vanilla widget art. |
| [Horizon Duo](https://github.com/woke/horizon-duo/tree/ios-iphone-duo) | 104 | 48,263 | Reviewed as an iOS alternative. The iOS job uses the packaging and audit from Horizon for iOS. |

The Android and iOS input patches also carry the desktop Toggle Sprint fix. `mobile/sources.json` records exact source revisions and links to the changes. Each build information archive records the distribution commit and includes the patches and upstream notices. [Mobile source pins](../mobile/sources.json)

Android release APKs use the development package ID. Set `ANDROID_DEV_KEYSTORE_BASE64` to a persistent debug keystore with the `androiddebugkey` alias and `android` passwords to sign successive APKs with the same identity. GitHub generates a temporary identity when the secret is empty. The iOS IPA needs signing with an Apple provisioning profile for device installation.

## HorizonsX server engine

The Windows and Linux x64 desktop archives contain the HorizonsX 0.3.5 dedicated engine for Minecraft 26.3. HorizonsX keeps its own repository and engine subtree. The integration pins the exact binary revision, checks its SHA-256, and exercises dedicated startup flags before packaging. The existing Horizon supervisor continues to handle local server settings, backups, and updates. [HorizonsX engine source](https://github.com/SaphirePay/HorizonX/tree/d901cc9e0fecb118641b9ea5b5c6136b92c7e9e6/horizonsx)
