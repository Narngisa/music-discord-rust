# Troubleshooting

Check the messages in the terminal running the bot first. For more detail:

```bash
RUST_LOG=info,discord_bot=debug,songbird=debug cargo run --release
```

## Songs that used to play no longer work

YouTube changes often. Update yt-dlp and Deno first, then restart the bot:

```bash
sudo pacman -Syu
```

Test yt-dlp without the bot:

```bash
yt-dlp -F "https://www.youtube.com/watch?v=jNQXAC9IVRw"
```

If this command fails, the problem is yt-dlp or the network, not the bot.

## `403 Forbidden` in the log

YouTube refused the audio download. The bot waits for the time YouTube specifies and retries once. If it still happens with every song, update yt-dlp and restart the bot.

## Other problems

| Problem | Fix |
| --- | --- |
| `ยังไม่ได้ตั้งค่า TOKEN` ("TOKEN is not set") | Run from the project folder and check that `.env` uses the name `TOKEN` |
| `config.json ไม่ถูกต้อง` ("config.json is invalid") | Fix the value named in the message. See the allowed values in the [installation guide](installation.md) |
| `Disallowed intents` appears, or the bot disconnects right after connecting | Turn on Message Content Intent in the Developer Portal |
| Commands do not appear in Discord | Check `GUILD_ID`, invite the bot with the `applications.commands` scope, then press `Ctrl+R` in Discord |
| The log shows `skip server ...` | The bot skipped that server. Check the ID in `GUILD_ID`, invite the bot to the server, then restart |
| `GUILD_ID ใน .env ต้องเป็น ID` ("GUILD_ID in .env must be an ID") or `ไฟล์ .env มีรูปแบบไม่ถูกต้อง` (".env has an invalid format") | Separate IDs with commas, without spaces or a trailing comma |
| The log shows `no server in GUILD_ID is usable` and the bot stops | Every server was skipped. Check all the IDs in `GUILD_ID` and invite the bot to at least one of them |
| Old or duplicate commands appear | Restart the bot, which clears global commands on every start, then press `Ctrl+R` in Discord |
| `/setup-music` cannot create the channel | Check the Manage Channels, Send Messages and Embed Links permissions |
| `/setup-music` finds the channel but does not rename it | Check the Manage Channels permission. Discord also limits how often a channel can be renamed, so try again in 10 minutes |
| Messages in the music channel are not deleted | Check the bot's Manage Messages permission in that channel |
| The embed is missing or does not update | Use `/setup-music` again |
| Images do not appear | The link may have changed. Open the links in `images` in a browser, then enter a new link |
| The music channel does not update when nothing is playing | If you use local image files, give the bot the Attach Files permission |
| `เปิดฐานข้อมูลไม่ได้` ("Cannot open the database") | Check write permission for the `data` folder. If you see `database is locked`, stop any other running copy of the bot. If the file is corrupted, move the file named in the message elsewhere |
| The bot cannot join the voice channel | Check the Connect and Speak permissions, and whether the channel is full |
| The bot joins but there is no sound | Check `/volume`, the bot's volume in Discord, and the log |
| yt-dlp cannot be run | Run `yt-dlp --version` as the same user that runs the bot |
| yt-dlp reports `Sign in to confirm you're not a bot` | YouTube is limiting your IP address. Wait a while or change networks |

## Start the music channel from scratch

Stop the bot, delete the music channel in Discord, and delete the files in `data` whose names start with that server's ID (this also deletes the saved queue). Then run the bot and use `/setup-music`.
