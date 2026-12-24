# Usage

The 20 songs, 2 minutes, 3 seconds, 10 seconds and volume 50 on this page are defaults. You can change them in [`config.json`](installation.md).

Join a voice channel first, then paste a YouTube link in the music channel or use `/play`.

## Commands

Command names on this page match the `config.json` included with the project. The only one it renames is `/setmusicroom`, which becomes `/setup-music`. Other text on this page is the built-in default. Change either in `commands` and `messages` in `config.json`.

| Command | Result |
| --- | --- |
| `/setup-music` | Creates the channel named in `config.json`. Admins only. If the channel already exists, the bot reuses it, updates its name and description, and recreates the embed if it is missing |
| `/play url` | Plays a song, or queues it if one is already playing |
| `/pause` | Pauses |
| `/resume` | Resumes from the same point |
| `/skip` | Skips to the next song, or stops if there is none |
| `/previous` | Returns to the previous song. The current song becomes the next one |
| `/stop` | Stops, clears the queue and leaves the voice channel |
| `/queue` | Shows the next 10 songs and how many more remain |
| `/nowplaying` | Shows the current song |
| `/loop mode` | Selects `off`, `track` or `queue` |
| `/volume level` | Sets the volume, 0-100. The default is 50 |
| `/help` | Shows brief instructions |

Every command reply is an embed that only the person who used the command can see. Yellow means a warning, and red means an error.

## Buttons in the music channel

The text, cover art, menu and buttons share one panel. Buttons appear only when there is a song. When the music ends, only the instructions remain.

| Button | Action |
| --- | --- |
| ⏸️ | Pauses, like `/pause` |
| ▶️ | Resumes, like `/resume` |
| ⏭️ | Skips the song, like `/skip` |
| ⏮️ | Returns to the previous song, like `/previous`. Disabled if there is no previous song |
| ⏹️ | Stops and leaves the channel, like `/stop` |
| 🔁 and the current mode | Replaces the control buttons with a menu for choosing `off`, `track` or `queue`. Press again to close it |
| 🔊 and the current volume | Opens a window for entering a volume from 0 to 100 |

The `config.json` included with the project uses the bar theme from the game Drunken Goddess Reflux, so the buttons appear as:

| Default button | ⏮️ | ⏸️ | ▶️ | ⏭️ | ⏹️ | 🔁 | 🔊 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Bar theme | ↩️ | 🧊 | 🍸 | 🤮 | 💀 | 🌀 | 📢 |

In this theme the loop modes are named ไม่วน ("no loop", `off`), แก้วเดิม ("same glass", `track`) and วนทั้งถาด ("loop the whole tray", `queue`).

Button results appear in the music channel panel, so everyone sees the same thing. The loop menu closes when you choose a mode or after 30 seconds. If an action fails, only the person who pressed the button sees the warning.

### Choose a song from the queue

The queue menu is in the panel and is disabled when no songs are waiting. The bot plays the chosen song immediately, then continues with the songs after it. What happens to the songs passed over, including the current one, depends on the loop mode:

- loop `off`: they are removed
- loop `track` or `queue`: they move to the end of the queue

You can go back up to 50 songs. `/stop` or leaving the voice channel clears the history.

The menu shows the first 25 songs in the queue, which is Discord's limit.

## Who can control the bot

- Music commands and buttons: people in the same voice channel as the bot. If the bot is not in a channel, the person must be in a voice channel.
- `/queue`, `/nowplaying`, `/help`: everyone

## Supported links

- YouTube, YouTube Music, Shorts and `youtu.be`. Livestreams are not accepted.
- Playlists use the first 20 entries. Any of those 20 that cannot be played are skipped.
- A link with both `v=` and `list=` adds the whole playlist, starting from its beginning rather than from the song in the link. YouTube Mix links (`list=RD...`) are the exception: they start from the song in the link.
- To add only one song, remove `&list=...` from the link.
- If a message has several links, the first one is used.

## Loop

| Mode | When a song ends | `/skip` |
| --- | --- | --- |
| `off` | Goes to the next song | Goes to the next song |
| `track` | Repeats the same song | Goes to the next song, then loops that one |
| `queue` | Moves the song to the end of the queue | Moves the skipped song to the end of the queue |

In every mode, `/skip` stops playback if the queue is empty. Songs that cannot be played are always removed.

## Why there is a wait before the sound starts

YouTube requires a short wait before audio can be downloaded, so the first song and any song you skip to show "กำลังโหลด" ("Loading") for about 5-20 seconds. The bot prepares the next song in advance, so songs that play in queue order have a shorter wait.

## Music channel

- The bot deletes every message people send. Song links are added to the queue.
- After you paste a link, the bot immediately replies that it is looking for the song, changes that message to the result, and deletes it after 3 seconds.
- Warnings and errors are deleted after 10 seconds.
- The panel shows the song title as a heading, with the status, duration, requester and cover art.
- The embed updates automatically, and the same message is reused after a restart.
- After a restart, the bot remembers the queue, the unfinished song, previous songs, loop mode and volume.
    - If people are still in the same voice channel, the bot resumes by itself, starting the unfinished song from the beginning.
    - If nobody is there, or the song was paused before the bot was stopped, join a voice channel and press the resume button. Adding a song also resumes the saved queue, with the new song at the end.
    - `/stop` and the bot leaving on its own still clear the queue as before.

## Leaving the voice channel automatically

The bot leaves after 2 minutes with nobody in the channel, or with nothing playing and an empty queue. Time does not count while a song is paused and people are still there.
