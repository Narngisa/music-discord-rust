# Set up the bot in Discord

## 1. Create the bot

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and create an application.
2. Go to the **Bot** page, press **Reset Token**, and put the value in `TOKEN` in `.env`.
3. On the same page, turn on **Message Content Intent** and save. The bot cannot connect without it.

If the token leaks, press **Reset Token** immediately. The old token will stop working.

## 2. Invite the bot to a server

Open this link, replacing `APPLICATION_ID` with the value from the **General Information** page:

```text
https://discord.com/oauth2/authorize?client_id=APPLICATION_ID&scope=bot%20applications.commands&permissions=3238928
```

| Permission | Used for |
| --- | --- |
| View Channels, Read Message History | Seeing channels and finding the existing embed |
| Send Messages, Embed Links | Sending embeds and notices |
| Manage Messages | Deleting messages in the music channel |
| Manage Channels | Creating the music channel |
| Connect, Speak | Joining voice channels and playing music |

If a channel has its own permission settings, give the bot these permissions in that channel too.

## 3. Find GUILD_ID

1. In Discord, turn on **User Settings > Advanced > Developer Mode**.
2. Right-click the server name and choose **Copy Server ID**.
3. Put the value in `GUILD_ID` in `.env`.

To use several servers, invite the bot to each one and separate the IDs with commas, without spaces:

```text
GUILD_ID=111111111111111111,222222222222222222
```

Each server has its own queue, music channel and volume.

Then run the bot and have an admin of each server use `/setup-music`. If `commands` in `config.json` does not rename it, the command is called `/setmusicroom`.
