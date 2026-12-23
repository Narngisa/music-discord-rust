use std::env;
use std::process::ExitCode;

use serenity::async_trait;
use serenity::model::Timestamp;
use serenity::model::id::GuildId;
use serenity::prelude::*;

struct Handler {
    guild_id: GuildId,
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, _ready: serenity::model::gateway::Ready) {
        let commands = [("ping", "Pong ?"), ("hello", "Say hello")];
        for (name, description) in commands {
            let command = serenity::builder::CreateCommand::new(name).description(description);
            if let Err(error) = self.guild_id.create_command(&ctx.http, command).await {
                eprintln!(
                    "Could not register /{name} in guild {}: {error}",
                    self.guild_id
                );
            }
        }
    }

    async fn interaction_create(
        &self,
        ctx: Context,
        interaction: serenity::model::application::Interaction,
    ) {
        let serenity::model::application::Interaction::Command(command) = interaction else {
            return;
        };
        if command.guild_id != Some(self.guild_id) {
            return;
        }

        let name = command.data.name.as_str();
        let content = match name {
            "ping" => {
                let received_at = Timestamp::now().timestamp_millis();
                let created_at = command.id.created_at().timestamp_millis();
                let latency_ms = received_at.saturating_sub(created_at).max(0);
                format!("Pong! Latency: {latency_ms} ms")
            }
            "hello" => "Hello!".to_owned(),
            _ => return,
        };
        let message = serenity::builder::CreateInteractionResponseMessage::new().content(content);
        let response = serenity::builder::CreateInteractionResponse::Message(message);

        if let Err(error) = command.create_response(&ctx.http, response).await {
            eprintln!("Could not reply to /{name}: {error}");
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    if env::var_os("DISCORD_TOKEN").is_none() || env::var_os("GUILD_ID").is_none() {
        if let Err(error) = dotenvy::dotenv() {
            if !error.not_found() {
                eprintln!(
                    "Could not load .env. Check that it is readable and contains valid assignments."
                );
                return ExitCode::FAILURE;
            }
        }
    }

    let token = match env::var("DISCORD_TOKEN") {
        Ok(token) if !token.trim().is_empty() => token,
        _ => {
            eprintln!("Set DISCORD_TOKEN in your environment or in the project's .env file.");
            return ExitCode::FAILURE;
        }
    };
    let guild_id = match env::var("GUILD_ID")
        .ok()
        .and_then(|id| id.parse::<u64>().ok())
    {
        Some(id) if id != 0 => GuildId::new(id),
        _ => {
            eprintln!("Set GUILD_ID to your Discord server ID in the environment or in .env.");
            return ExitCode::FAILURE;
        }
    };

    // Set gateway intents, which decides what events the bot will be notified about
    let intents = GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::DIRECT_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT;

    // Create a new instance of the Client, logging in as a bot.
    let mut client = Client::builder(&token, intents)
        .event_handler(Handler { guild_id })
        .await
        .expect("Err creating client");

    // Start listening for events by starting a single shard
    if let Err(why) = client.start().await {
        println!("Client error: {why:?}");
    }
    ExitCode::SUCCESS
}
