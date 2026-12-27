# Horizon Web

This package runs a single-player Horizon client on your computer with WebGPU. It uses Minecraft Java Edition **26.4.1** resources. The desktop Horizon Offline 0.7.1 build uses **26.3** resources. Keep each version in its own folder.

## Start the client

1. Extract the entire Horizon Web archive.
2. Open a terminal in the folder containing `launch.py`. With Python 3.11 or newer, run `python3 launch.py /path/to/prepared-resources`. On Windows you can use `py -3` in place of `python3`.
3. When the terminal prints the address, open [the launcher](http://127.0.0.1:3000/) in a WebGPU browser with WebAssembly JavaScript Promise Integration, such as Chrome 137 or newer. Choose a player name for solo play.
4. Keep the terminal open while playing. Close the game before stopping the server with Ctrl+C.

The launcher serves files only on your computer. It builds the resource pack in temporary storage. Your saves and cached files belong to this browser profile and site address. Back up worlds before clearing browser data. Changing the hostname or port can make a different set of worlds appear.

If port 3000 is busy, add `--port 3001` and use the new address shown. For startup issues, visit [browser diagnostics](http://127.0.0.1:3000/diagnostics.html) on your chosen port. The local package runs without the public site's multiplayer bridge.

## Prepare game files

If you already have a 26.4.1 folder containing `horizon-resources.json` and `assets/`, use that folder. Otherwise use the matching preparer from [ekaii's browser port](https://forgejo.ekaii.fr/exo/horizon-web). Install Git, stable Rust and JDK 25. On Ubuntu, install the build tools and the ALSA and udev development headers.

Use your installed Minecraft Java Edition 26.4.1 files and the corresponding vanilla server JAR. In a new directory run the following commands, replacing the two example paths with your own. A local source build already has the pinned checkout, so you can run the last command from that checkout.

```sh
git clone https://forgejo.ekaii.fr/exo/horizon-web.git
cd horizon-web
git checkout --detach 10ed8d0864ca10248424fa62606f99757111e430
cargo run --locked --release -p horizon-prepare -- --prepare --minecraft-dir "/path/to/.minecraft" --server-jar "/path/to/server.jar"
```

The default output is `.local/horizon-client/26.4.1` inside the checkout. Give its full path to `launch.py`. The launcher checks the version before serving the pack. Keep prepared files private. The downloadable code archive excludes game files, accounts and saves.

The archive includes the engine source URL and revision in `BUILD.json`, license texts, and third-party notices. Horizon Web builds on [waaberi's browser port](https://github.com/waaberi/horizon/tree/browser/wasm-ready) and [Horizon](https://github.com/horizon-rust/horizon).
