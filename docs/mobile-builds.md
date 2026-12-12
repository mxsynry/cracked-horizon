# Mobile builds and hosting sources

**launcher compile** builds the Android ARM64 APK and unsigned iPhone and iPad IPA alongside the desktop archives. Each mobile job checks out its pinned source, applies the patches under `mobile/`, compiles the app and runs the port's package audit. The release includes the two apps, their build information and a shared `SHA256SUMS` file. [Launcher compile](https://github.com/mxsynry/cracked-horizon/actions/workflows/launcher-compile.yml)

## Build just the mobile apps

Open [Horizon mobile build](https://github.com/mxsynry/cracked-horizon/actions/workflows/mobile-build.yml), select **Run workflow** on `main`, and choose `both`, `android` or `ios`. Each successful job uploads its own artifact to the run summary. Unzip `Horizon-Mobile-Android-arm64` for the APK or `Horizon-Mobile-iOS` for the unsigned IPA. This workflow runs independently of the desktop jobs and leaves releases unchanged.

Set the repository variable `HORIZON_MSA_CLIENT_ID` to configure Microsoft sign-in for the iOS launcher. The IPA builds with sign-in unconfigured when the variable is empty.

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

Both patches also carry the desktop Toggle Sprint fix. `mobile/sources.json` records exact source revisions and links to the changes. Each build information archive records the distribution commit and includes the patches and upstream notices. [Mobile source pins](../mobile/sources.json)

Android release APKs use the development package ID. Set `ANDROID_DEV_KEYSTORE_BASE64` to a persistent debug keystore with the `androiddebugkey` alias and `android` passwords to sign successive APKs with the same identity. GitHub generates a temporary identity when the secret is empty. The iOS IPA needs signing with an Apple provisioning profile for device installation.

## HorizonsX server engine

The Windows and Linux x64 desktop archives contain the HorizonsX 0.3.5 dedicated engine for Minecraft 26.3. HorizonsX keeps its own repository and engine subtree. The integration pins the exact binary revision, checks its SHA-256, and exercises dedicated startup flags before packaging. The existing Horizon supervisor continues to handle local server settings, backups, and updates. [HorizonsX engine source](https://github.com/SaphirePay/HorizonX/tree/d901cc9e0fecb118641b9ea5b5c6136b92c7e9e6/horizonsx)
