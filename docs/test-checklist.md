# Checklist for testing in a real server

Command names on this page match the `config.json` included with the project. Button names and text are the built-in defaults. Compare them with the current theme in [Usage](usage.md).

Use at least 2 accounts: an admin and a regular member.

## Getting started

- [ ] The bot is online, all 12 commands appear, and there is no `/ping` or `/hello`
- [ ] A regular member cannot use `/setup-music`
- [ ] An admin uses `/setup-music` and gets a channel and an embed with instructions, with no buttons yet
- [ ] Using it again does not create another channel
- [ ] Change `room_name` in `config.json`, restart, and use it again. The existing channel is renamed
- [ ] Rename a command in `config.json` and restart. The new name works, and the help page shows it
- [ ] An embed from an older version changes to the new panel when the bot starts
- [ ] Delete the embed and use the command again. A new embed appears in the same channel

## Audio

- [ ] `/play` with one song sounds clear, without stuttering
- [ ] While waiting for sound, "กำลังโหลด" ("Loading") appears, then changes to "กำลังเล่น" ("Playing") when the sound starts
- [ ] The next song in the queue starts faster than the first
- [ ] Music plays for more than 10 minutes without the sound dropping out
- [ ] `/pause` then `/resume` continues from the same point
- [ ] `/volume` at 0, 50 and 100 really changes the volume
- [ ] `/play` while a song is playing queues the new song, which starts by itself when the current one ends
- [ ] `/stop` stops, clears the queue and leaves the channel

## Loop and skip

- [ ] `off`, `track` and `queue` work as described in the guide when a song ends
- [ ] Skipping in `track` mode goes to the new song and loops it
- [ ] Skipping in `queue` mode moves the old song to the end
- [ ] Skipping the last song stops playback, and the bot leaves within 2 minutes

## Music channel

- [ ] After pasting a link, the message is deleted, the song is queued and the embed updates
- [ ] After pasting a link, a message says the bot is looking for the song, changes to the result, and disappears after 3 seconds
- [ ] An ordinary message is deleted, and the warning disappears after 10 seconds
- [ ] Shorts, YouTube Music and `youtu.be` links work
- [ ] A playlist with more than 20 songs uses the first 20 entries and shows a notice
- [ ] A YouTube Mix link (`list=RD...`) starts from the song in the link
- [ ] Livestream links are rejected
- [ ] When a song starts, the cover art, the song title as a heading, and 7 emoji buttons all appear in one panel
- [ ] Pressing ⏸️ ▶️ ⏭️ ⏹️ updates the embed without a separate message
- [ ] Press 🔁 and choose every mode. The button shows the new mode
- [ ] Press 🔊 and enter 30: the volume changes. Enter 101: only the person who pressed it sees a warning
- [ ] Choosing the third song from the queue menu in loop `off`, `track` and `queue` works as described in the guide
- [ ] Pressing 🔁 replaces the control buttons with the menu, while the cover art and queue menu stay in place. Pressing again closes it, and it closes by itself after 30 seconds
- [ ] The queue menu shows "คิวว่าง" ("Queue is empty") and is disabled when no songs are waiting
- [ ] Pressing ⏮️ returns to the previous song, and the current song becomes the next one. The button is disabled if there is no previous song
- [ ] Change text and emoji in `messages` and restart. The text in Discord changes to match
- [ ] When the music ends, the buttons disappear and the instructions return
- [ ] All replies and warnings are embeds
- [ ] Images appear in the music channel when nothing is playing, in `/help`, and in normal replies, warnings and errors

## Permissions and leaving

- [ ] People who are not in a voice channel cannot control music but can use `/queue`, `/nowplaying` and `/help`
- [ ] People in a different voice channel cannot control music
- [ ] When everyone leaves the voice channel, the bot leaves within 2 minutes
- [ ] When paused for more than 2 minutes with people present, the bot does not leave
- [ ] Disconnecting the bot manually clears the queue, and `/play` works again

## Restart

- [ ] When stopped with `Ctrl+C`, the bot leaves the voice channel
- [ ] After starting again, the same embed updates and its buttons still work
- [ ] Stop the bot with songs queued and stay in the voice channel. After starting again, it rejoins and resumes by itself with the queue in the same order
- [ ] Stop the bot and leave the voice channel. After starting again, the queue is still shown, and you can join and press resume
- [ ] Do the same again, but paste a link instead of pressing resume. The saved song starts and the new song goes to the end of the queue
- [ ] The loop mode, volume and previous button are unchanged
- [ ] After `/stop` and a restart, the queue is empty

## Several servers

- [ ] With two servers in `GUILD_ID`, all commands appear in both, without duplicates
- [ ] The original server (the first ID) keeps its music channel and queue
- [ ] Different songs play in both servers at the same time, without mixing up their queues, loop modes, volumes or music channels
- [ ] After `/stop` in one server, the other keeps playing
- [ ] After adding the ID of a server the bot has not been invited to, the log shows `skip server` and the other servers still work
