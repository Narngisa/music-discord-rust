# Build on Arch Linux

First install the programs and set up `.env` by following steps 1 and 2 of the [installation guide](installation.md). Run every command from the project folder.

## 1. Build

```bash
cargo build --release --locked
```

- `--release` turns on optimizations. Use it when running the bot for real.
- `--locked` uses only the library versions in `Cargo.lock`.

The first build needs an internet connection to download libraries and takes longer than later builds.

The resulting file is `target/release/discord-bot`.

## 2. Run

```bash
./target/release/discord-bot
```

Run it from the project folder, because the bot reads `.env` and `config.json` and stores its data in `data/` relative to the folder it is run from. The machine also needs yt-dlp and Deno, because they are not included in the built file.

The bot is ready when you see `logged in as ...`. Press `Ctrl+C` to stop it.

## Rebuild

- After changing code in `src/`: stop the bot, run the command in step 1 again, then start the bot.
- After changing `.env` or `config.json`: no rebuild is needed. Just restart the bot.

## Remove build files

```bash
cargo clean
```

This deletes the whole `target/` folder. It does not affect `.env` or `data/`. The next build starts from scratch.

## Build errors

| Problem | Fix |
| --- | --- |
| `rustup could not choose a version of cargo to run` | Run `rustup default stable` |
| Compilation fails because Rust is too old | Run `rustup update stable` |
| `cmake`, `cc` or `opus` is not found | Run the `pacman` command in step 1 of the [installation guide](installation.md) again |
