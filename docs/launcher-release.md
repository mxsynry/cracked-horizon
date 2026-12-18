## Horizon Offline 0.7.0

- Desktop packages now include the game built with the launcher. Select the newest compatible standard installation in **Versions** to use it. Older pins, imports and native mod builds keep their own programs.
- The game refreshes equipped local cosmetics while you play. Single-player cosmetics are on by default for new settings. The game respects an existing choice to hide them.
- Offline profiles can negotiate encryption with servers that accept guests. The server still decides who can join.
- **HorizonX** runs the dedicated engine on Windows x64 and ARM64, Intel and Apple Silicon Macs, and Linux x64. The server panel can save a new TCP port, request a one-hour NAT-PMP mapping and release it early. Tailscale detection also checks for an active address.
- **Starling for Android** adds a separate ARM64 app with touch controls, a mod catalog and performance tools. Install it alongside Horizon Mobile to keep separate profiles.
- Android adds motion sensor fallbacks. iOS adds gyroscope aiming, sensitivity controls and native Liquid Glass on iOS 26.
- Both Horizon Mobile apps support the Horizon payload handshake. For Java Edition, choose **Play → Vanilla** and install the corresponding Amethyst companion.

## Downloads

Choose one desktop archive or the mobile app for your device. Extract the entire desktop archive so the launcher can find its game and server engine. The iOS apps need signing. Java on iOS also requires a compatible JIT setup.

The release includes `SHA256SUMS` and a build information archive for each mobile app. See [Mobile installation and sources](https://github.com/mxsynry/cracked-horizon/blob/main/docs/mobile-builds.md).
