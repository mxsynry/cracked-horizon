# Horizon Offline credits

Twelve repositories supply application code, selected changes or compatibility tests. Eleven contribute to the desktop, mobile, server or web builds. The twelfth supplies the reader types for a separate test. This count covers direct project integrations. Dependency libraries, toolchains, earlier mirrors and design references are listed separately.

| Source | Contribution |
| --- | --- |
| [Horizon](https://github.com/horizon-rust/horizon/commit/8e1dd4400312fe507c9e9dc9ccc429f1666aac2a) | Ludovic Marie, the Horizon Team and contributors. The Rust game, desktop launcher and server are based on Horizon. The mobile ports also use Horizon's protocol and engine. |
| [HorizonX](https://github.com/SaphirePay/HorizonX/tree/06c32e480571f14bd74f94ed6166b79370a595a1) | SaphirePay and contributors. Dedicated desktop engine 0.3.10 for Minecraft 26.3. |
| [Horizon Android](https://github.com/GoyDevv/Horizon-Android/tree/5ad955a955f3c8ab63da3b7e0cbd26924f38e964) | GoyDevv and contributors. Native Android launcher, controls, renderer and game. |
| [Horizon iOS](https://github.com/Kelly-Inc/horizon-ios/tree/cd2fbebaac98c43dcaa9492e139bc787617895ff) | Kelly-Inc and contributors. The native iPhone and iPad port is carried in this repository and applied to [official Horizon source](https://github.com/horizon-rust/horizon/tree/f644096b6fb423417665efbf1c46b5e53a1a6233). |
| [JuanLuci's Starling](https://github.com/JuanLuci/starling/commit/03d28a0a758ca8eb222f37909f392dccc7619fa1) | Android fallback for a shader pack with no usable passes. |
| [Horizon Mobile](https://github.com/CheezerOrg/horizon-mobile/commit/1257f1a29fbaed3e5a3d8b007a692d250f2df64e) | CheezerOrg's iOS status bar and home indicator changes. |
| [Starling](https://github.com/starling-client/starling/tree/97dd36553a67cbd7af3038603464f7725b9efaa0) | Android launcher, controls, catalogs and performance tools from the MIT release, over the pinned [Horizon engine](https://github.com/horizon-rust/horizon/tree/0dcc114b8d4c29d5f7a3ce398f6ee67eabe93674). |
| [Amethyst Android](https://github.com/AngelAuraMC/Amethyst-Android/tree/9423d6054115767b56de7ed0b83ed18fc1eba3c2) | AngelAuraMC and contributors. Android Java Edition companion. |
| [Amethyst iOS](https://github.com/AngelAuraMC/Amethyst-iOS/tree/f98c4133c72d39e06ceac42b57cc4477c52105fc) | AngelAuraMC and contributors. Java runtime integration, graphics bridge and profile tools used by Horizon Vanilla on iPhone and iPad. |
| [Amethyst Offline](https://github.com/DumDum192/Amethyst-Offline/tree/d915ec3d59c4937b0a0407ca1c31d420697a7012) | DumDum192's companion build changes, including the iOS Mach header and linker fixes. |
| [Horizon Web](https://forgejo.ekaii.fr/exo/horizon-web/src/commit/10ed8d0864ca10248424fa62606f99757111e430) | ekaii's WebGPU client, browser shell and resource packing code. The browser package uses a separate engine revision for Minecraft 26.4.1. |
| [FolaMC](https://github.com/Fola-Org/FolaMC/tree/c86796298171e3b091a3bc66a7b300ce37e32ab6) | Fola-Org and contributors. FolaMC reader types adapted in the [standalone export test](launcher/tests/folamc.rs) under GPL-3.0-or-later. The desktop launcher implements the archive formats independently. |

## Lineage and tools

The desktop project began from the [rdbtCVS mirror](https://github.com/rdbtCVS/horizon). Horizon Web builds on [waaberi's browser port](https://github.com/waaberi/horizon/tree/browser/wasm-ready). The HorizonX build uses [Horizon Mixins](https://github.com/horizon-rust/horizon-mixins/tree/4b21053b491513f3991272cca1898e39889de06c). The Amethyst projects build on the work of PojavLauncher contributors.

[FreeSM Launcher](https://github.com/FreesmTeam/FreesmLauncher), [Horizon Offline Launcher](https://github.com/gerdaroot/Horizon-Offline-launcher), [Elyhorizon](https://github.com/kkerneldev/Elyhorizon), [Horizon Atlas](https://github.com/nezbut/horizon-atlas) and SKlauncher informed the account and content workflows.

Daniel Draper's HostStick informed the portable folders, software picker and backup workflow in the Java hosting view. [HostStick](https://github.com/dancrafthero/HostStick/tree/9a8f312f64eacd20a5f50d581d40e94d8fe673f1)

Hotwire and Modrinth Extras informed the Library workflow. [Hotwire](https://github.com/dearIrene/hotwire-public) · [Modrinth Extras](https://github.com/creeperkatze/modrinth-extras)

## Licenses and source pins

- [Horizon license](LICENSE), [earlier licenses](LICENSES) and [third-party notices](THIRD_PARTY_NOTICES.md)
- [Mobile revisions and patches](mobile/sources.json), [mobile licenses](mobile/licenses), [Starling notices](mobile/licenses/Starling-NOTICES.md) and [build instructions](docs/mobile-builds.md)
- [HorizonX engine sources and checksums](packaging/horizonx/engine.json) and [Horizon Web build](packaging/browser/build.py)
- [FolaMC notice](launcher/tests/fixtures/folamc-NOTICE.txt) and [GPL v3](LICENSES/GPL-3.0.txt)

Minecraft, Mojang and Microsoft are trademarks of their respective owners. This project is independent of Mojang and Microsoft.
