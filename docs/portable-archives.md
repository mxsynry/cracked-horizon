# Move an instance or server

Horizon Offline 0.7.1 reads and writes two ZIP-based formats. Use **Horizon (.hfmc)** for a Horizon target or **Sunrise (.sfmc)** for a Sunrise target. Both can carry a client instance or a local server. This is version 1 of the Horizon Offline format. FolaMC publishes separate client formats. No Sunrise runtime is bundled, and compatibility with a particular external Sunrise build is unverified.

## Client instances

Stop the game. Choose **Export** for the selected instance, select the target and tick the worlds you want. The archive includes settings, resource packs, shader packs and Horizon mods. Dropping it on the launcher makes a new instance. A Sunrise target still requires compatible content. The launcher does not convert mods, worlds or shaders between engines.

```sh
horizon-launcher instance export Oceans --format hfmc --world Reef --out oceans.hfmc
horizon-launcher instance import oceans.hfmc
```

For an instance without a world, omit `--world`. Repeat it to include more worlds. The default command format is Modrinth, so always supply `--format` when using the command line for these formats.

## Local servers

Stop the server, open **HorizonX → Backups** and choose an export format. The launcher reads the world named in `server.toml` and includes portable settings and supported mod and pack files. Export from the machine hosting the files. The archive excludes the server executable, login settings, control credentials, allowlists and local paths.

```sh
horizon-launcher servers export Reef --out reef.sfmc
horizon-launcher servers import reef.sfmc --out reef-restored
```

Choose a folder that does not yet exist. Dropping a server archive on the launcher creates a fresh folder under `server-imports`. Inspect the files before adding the folder to your server list. Importing the data never starts a server. Choose a compatible engine, set your port and review access settings before hosting.

## Before sharing

Client exports include saved multiplayer server addresses. Player data folders are left out of exported worlds, but worlds, third-party settings and mods can include private content. Review the archive and redistribution permissions before sending it. Only install trusted mods. Keep a complete backup separately.

## Format and FolaMC support

Each archive has a root `fola.instance.json` with `format_version` 1, a display `name`, `game_version`, `engine` (`horizon` or `sunrise`) and `kind` (`client` or `server`). Client files live under `minecraft/`. Servers use `server/server.toml`, `server/world/` and folders for supported add-ons. Import checks the extension, engine, kind and file paths. A client archive and a server archive are separate files.

For FolaMC clients the launcher also exports **.fmcpack** with a Modrinth-style index and overrides, and **.fmczip** with bundled files. [Reader tests](../launcher/tests/folamc.rs) check the exported metadata against FolaMC's configuration and pack types. FolaMC Java imports use the declared game and loader versions. Local runtime paths and launch arguments stay under the receiving launcher's control.
