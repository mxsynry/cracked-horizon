## Horizon Offline 0.7.1

### Phones and tablets

- Download **Install-Horizon-iOS.zip** or **Install-Horizon-Android.zip** and open **Horizon Mobile** first. Each package includes the native game and a separate Vanilla Java companion. Sign both IPAs if you install both. Java on iOS needs a compatible JIT setup.
- On iPhone or iPad, tap your profile on **Play** to save an offline name. **Library** opens worlds, servers and screenshots. **Play → Game mode** switches between Horizon, Clean Horizon and Java Edition. You can import prepared game files from a ZIP.
- On Android, open **Play → Vanilla** to choose a mode. Both Java companions now let you choose an offline name for installed versions and return to Horizon.
- Mobile update checks follow Horizon Offline releases. The Android updater checks the native APK filename and SHA-256 digest.

### Desktop and hosting

- Desktop packages now include the game built with the launcher. Select the newest compatible standard installation in **Versions** to use it. Older pins, imports and native mod builds keep their own programs.
- The game refreshes equipped local cosmetics while you play. Single-player cosmetics are on by default for new settings. The game respects an existing choice to hide them.
- Offline profiles can negotiate encryption with servers that accept guests. The server still decides who can join.
- Export Horizon or Sunrise client and server data as `.hfmc` or `.sfmc`. Drop an archive on the desktop launcher to restore a new copy. Client packs also support `.fmcpack` and `.fmczip`. [Format and compatibility](https://github.com/mxsynry/cracked-horizon/blob/main/docs/portable-archives.md)
- **HorizonX 0.3.10** runs the dedicated engine on Windows x64 and ARM64, Intel and Apple Silicon Macs, and Linux x64. The server panel can save a new TCP port, request a one-hour NAT-PMP mapping and release it early. Tailscale detection also checks for an active address.
- **Starling for Android** adds a separate ARM64 app with touch controls, a mod catalog and performance tools. Install it alongside Horizon Mobile to keep separate profiles.
- Android adds motion sensor fallbacks. iOS adds gyroscope aiming, sensitivity controls and native Liquid Glass on iOS 26.

### Browser

The separate [Horizon Web workflow](https://github.com/mxsynry/cracked-horizon/actions/workflows/web-build.yml) builds a local WebGPU launcher for solo play with prepared 26.4.1 files. [Setup and source credits](https://github.com/mxsynry/cracked-horizon/blob/main/README.md#horizon-web)

## Downloads

Extract the entire desktop archive so the launcher can find its game and server engine. For Starling alone, install `Horizon-Starling-Android-arm64.apk`.

The release includes `SHA256SUMS` and a build information archive for each mobile app. See [Mobile installation and sources](https://github.com/mxsynry/cracked-horizon/blob/main/docs/mobile-builds.md).
