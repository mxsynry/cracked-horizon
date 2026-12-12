## What's new

- **Play → Vanilla** on Android and iOS offers a clean native profile with separate saves or a Java release in [the Amethyst companion](https://github.com/mxsynry/cracked-horizon/actions/workflows/vanilla-mobile.yml). [Setup and device requirements](https://github.com/mxsynry/cracked-horizon/blob/main/docs/mobile-builds.md)
- Mod updates on macOS now move files atomically. A failed update keeps the backup if the original file has not been restored.
- Updated the desktop game and launcher to Horizon upstream `8e1dd440`, including startup cache warming, HTTPS download enforcement, rendering improvements, and multiplayer fixes.
- The launcher uses HorizonsX 0.3.5 for default local servers on Windows and Linux x64. The existing server controls, worlds, backups, and custom engine settings carry over.
- Added the Android ARM64 APK and unsigned iPhone and iPad IPA to the launcher build and release. Android falls back with a message when a shader pack cannot load any passes. iOS hides the system bars over the game. Both mobile builds carry the Toggle Sprint fix for keyboards.
- Offline names and skin heads show in the account switcher. Import public skins from Minecraft, Ely.by, or TLauncher and keep them for offline play.
- Wardrobe supports local cosmetic JSON files. The matching Horizon game build displays them on your own player.
- Prepare & Play repairs old block behaviour exports that lack fluid definitions.
- Both Windows build jobs compare native mod error paths consistently.
- The rebuilt Horizon game keeps Toggle Sprint armed while you stand still. Move forward to sprint.

## Downloads

Choose the launcher archive or mobile app for your device. The iOS IPA requires signing before installation. The release includes `SHA256SUMS` and the exact mobile source revisions and patches in the build information archives.

The launcher can install signed upstream Horizon builds. For the sprint fix and in-game local cosmetics, build and import the separate Horizon game from **Actions → Horizon game build**.
