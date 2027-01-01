
## Earlier Horizon Offline bundles

### 0.7.7

- Grouped Play, Library, Servers and Appearance in the sidebar. Split joining from hosting and added one Player access setting for Horizon hosts.
- Added public Xyrios skin and cape previews, opened from Appearance through the SKlauncher gallery.
- Exposed exact Fabric, Quilt, Forge and NeoForge versions in the default Java instance picker. The downloader learned to trust system certificates for school and workplace proxies.

### 0.7.6

- Added desktop Modrinth and CurseForge browsing for Java content, compatible file selection, Java runtime management and automatic repair of incomplete installations.
- Added a mixed hosting mode with verified identities and separate guests. The desktop official server entry installs the current signed Horizon client.
- Added automatic releases after desktop and mobile packaging succeeds and made Performance mode the default on older Windows builds.

### 0.7.5

- Xbox-only Microsoft accounts display the gamertag and can keep a local player name, skin and cape.
- Desktop Accounts gained `.horizonlook` import and export, official skin upload and reset, owned cape selection, and experimental Java profile renaming.

### 0.7.4

- The iOS Vanilla companion gained Horizon's own Play screen with release selection, accounts, library and settings.
- The native iOS build stages the reviewed port from Horizon source. The installation ZIP pairs the native game with the Java companion.

### 0.7.3

- Desktop added a Microsoft application ID setting and a way to refresh or clear that setup from Accounts.

### 0.7.2

- Mobile gained portable libraries and backups, skin and cape catalogs, offline friend names, and simpler navigation.
- Android added APK update checks. iOS added Liquid Glass, gyro settings and skin imports through Files.

### 0.7.1

- Android and iOS builds began shipping native and Vanilla companions together.
- The launcher learned Horizon and Sunrise archives for client instances and server folders. The Horizon Web workflow builds a separate WebGPU package.

### 0.7.0

- Desktop launcher packages included a matching native game, HorizonX engines and the refreshed Starling build.
- The server panel gained editable ports and NAT-PMP controls. Mobile builds gained gyroscope fallbacks and more reliable guest joining.

### 0.6.1 and 0.6.0

- Updated upstream Horizon, bundled HorizonX for desktop hosting and included ARM64 Android APK and iOS IPA builds in the launcher workflow.
- Rebuilt stale prepared fluid data and fixed the Windows path separator assertion and toggle sprint.

### 0.5.0 and 0.4.1

- Introduced the HorizonX launcher entry, local cosmetics, offline profile portraits and grouped CI repairs.
- Windows CI started comparing native mod paths independently of slash style. The launcher could add a Vanilla Java instance beside Horizon.

## Launcher references

- FreeSM's 37 published release notes were reviewed, from 7.2 through 3.1.0. Its Java discovery, pack recovery and account tools informed this work. [FreeSM releases](https://github.com/FreesmTeam/FreesmLauncher/releases)
- Hotwire documents an in-game catalog and runtime Fabric changes. Its license restricts use by client projects. [Hotwire source and license](https://github.com/dearIrene/hotwire-public)
- Modrinth Extras demonstrates actions on search cards and download profiles that set Minecraft and the loader. Horizon uses the selected instance as the target for its own compatible-file installer. [Modrinth Extras source and screenshots](https://github.com/creeperkatze/modrinth-extras)
- SKlauncher informed the launcher feature checklist for Java management, mod content and offline instances. [SKlauncher](https://skmedix.pl/)
