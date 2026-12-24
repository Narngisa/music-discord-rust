# Install on Arch Linux

## 1. Install the programs

```bash
sudo pacman -Syu --needed base-devel rustup yt-dlp deno cmake opus
rustup default stable
rustup component add rust-analyzer clippy rustfmt
```

- **yt-dlp** fetches information and audio from YouTube
- **Deno** runs the JavaScript that yt-dlp needs for YouTube
- **opus** and **cmake** are used for Discord audio

Check that everything is installed:

```bash
rustc --version
yt-dlp --version
deno --version
```

## 2. Configure

First finish [setting up the bot in Discord](discord-setup.md), then run this in the project folder:

```bash
cp -n .env.example .env
chmod 600 .env
```

Edit `.env` so it has these two values:

- `TOKEN`: the bot's token. Never send it to anyone or put it in git.
- `GUILD_ID`: the server ID. For several servers, separate the IDs with commas, without spaces, for example `111,222`.

If you have an older `.env` that uses the name `DISCORD_TOKEN`, rename it to `TOKEN`.

### Customize with `config.json` (optional)

| Setting | Meaning | Default |
| --- | --- | --- |
| `room_name` | Music channel name, 1-100 characters. Discord uses lowercase and replaces spaces with hyphens | `music-room` |
| `room_topic` | Channel description, up to 1024 characters | วางลิงก์ YouTube เพื่อเพิ่มเพลง ("Paste a YouTube link to add a song") |
| `embed_color` | Color of embeds and the music channel panel, as `#RRGGBB` | `#5865F2` |
| `default_volume` | Initial volume, 0-100. After that the bot remembers the last value | `50` |
| `playlist_limit` | Maximum songs per playlist, 1-100 | `20` |
| `idle_seconds` | Idle time before leaving the voice channel, 1-86400 seconds | `120` |
| `reply_seconds` | How long the reply to a pasted link stays visible, 1-300 seconds | `3` |
| `notice_seconds` | How long warnings and errors stay visible in the music channel, 1-300 seconds | `10` |
| `images` | Images | No images |
| `commands` | Name of each command | The original names of all 12 commands |
| `messages` | All text and emoji shown in Discord | See the file |

In `commands`, edit only the values on the right. For example, `"play": "เล่น"` changes `/play` to `/เล่น`. Names can be 1-32 characters long and use letters (including Thai), digits, `-` and `_`. They cannot contain spaces or uppercase letters, and must be unique. The file included with the project renames `/setmusicroom` to `/setup-music`, which is the name used in this guide.

In `images`, use a file in the project folder such as `img/bar.jpg` (jpg, png, gif or webp, up to 10 MB), an `https://` link, or `""` for no image:

- `idle`: large image in the music channel when nothing is playing
- `help`: large image in `/help`
- `normal`, `warning`, `error`: small image for normal replies, warnings and errors

The configured images belong to Alliance Arts and WHO YOU (the game Drunken Goddess Reflux). They are linked from the Steam page for personal use. If you publish the bot, change the images or get permission first.

If you switch to local files, you must also give the bot the Attach Files permission.

In `messages`:

- Words in `{ }`, such as `{title}`, are placeholders the bot fills in. You can move or delete them, but not rename them.
- Use `\n` for a new line. Bold text, written `**text**`, works in replies and in the panel.
- `emoji_...` takes a single emoji, or a server emoji written `<:name:ID>`.
- `about_...` is a command description, and `param_...` describes an input field.
- The file included with the project uses the bar theme from Drunken Goddess Reflux. Delete any line in `messages` to return it to the standard text.
- If a message breaks the rules, the bot reports its name and does not start.

Settings you leave out use their defaults. Restart the bot after making changes. If you change the channel name or description, also use `/setup-music` again. Never put the token in this file.

## 3. Run

Always run from the project folder, because the bot reads `.env` and `config.json` and stores each server's data in `data/<GUILD_ID>.db` relative to the folder it is run from.

If you are updating from a version that used `data/bot.db`, put the original server's ID first in `GUILD_ID` for the first start. The bot will move the existing queue and music channel to that server. Stop the old bot first.

```bash
cargo run --release
```

The bot is ready when you see `logged in as ...`. Press `Ctrl+C` to stop it. The bot leaves the voice channel before shutting down.

## Check the code

```bash
cargo clippy --all-targets
cargo test
cargo test -- --ignored   # fetches real audio from YouTube, needs an internet connection
```
