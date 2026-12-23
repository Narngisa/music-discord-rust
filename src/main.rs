mod bot;
mod commands;
mod config;
mod links;
mod panel;
mod player;
mod store;
mod voice_rules;
mod ytdlp;

use std::{process::ExitCode, sync::Arc};

use poise::FrameworkError;
use serenity::all::{
    Client, ComponentInteraction, EditInteractionResponse, FullEvent, GatewayIntents, Interaction,
};
use songbird::{SerenityInit, Songbird};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::OnceCell,
};
use tracing_subscriber::EnvFilter;

use crate::{bot::Bot, commands::Error, panel::Action};

#[tokio::main]
async fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let config = match config::load() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    match run(config).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(config: config::Config) -> Result<(), Error> {
    let guild = config.guild;
    let voice = Songbird::serenity();
    let running_bot = Arc::new(OnceCell::<Arc<Bot>>::new());

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(),
            command_check: Some(|ctx| {
                Box::pin(async move { Ok(ctx.guild_id() == Some(ctx.data().guild)) })
            }),
            event_handler: |ctx, event| {
                Box::pin(
                    async move { handle_event(ctx.serenity_context, event, ctx.user_data).await },
                )
            },
            on_error: |error| Box::pin(handle_error(error)),
            allowed_mentions: Some(serenity::all::CreateAllowedMentions::new()),
            initialize_owners: false,
            ..Default::default()
        })
        .setup({
            let voice = voice.clone();
            let running_bot = running_bot.clone();
            move |ctx, ready, framework| {
                Box::pin(async move {
                    let commands = &framework.options().commands;
                    poise::builtins::register_in_guild(ctx, commands, guild).await?;
                    tracing::info!("logged in as {}", ready.user.name);
                    let bot = Bot::start(ctx.clone(), guild, voice);
                    let _ = running_bot.set(bot.clone());
                    Ok(bot)
                })
            }
        })
        .build();

    let intents = GatewayIntents::GUILDS
        | GatewayIntents::GUILD_VOICE_STATES
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT;
    let mut client = Client::builder(&config.token, intents)
        .framework(framework)
        .register_songbird_with(voice)
        .await?;

    let shards = client.shard_manager.clone();
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::spawn(async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        tracing::info!("shutting down");
        if let Some(bot) = running_bot.get() {
            bot.shutdown().await;
        }
        shards.shutdown_all().await;
    });
    client.start().await?;
    Ok(())
}

async fn handle_event(
    ctx: &serenity::all::Context,
    event: &FullEvent,
    bot: &Arc<Bot>,
) -> Result<(), Error> {
    match event {
        FullEvent::Message { new_message } => bot.room_message(new_message).await,
        FullEvent::InteractionCreate {
            interaction: Interaction::Component(component),
        } => press_button(ctx, component, bot).await?,
        FullEvent::VoiceStateUpdate { new, .. }
            if new.channel_id.is_none() && new.user_id == ctx.cache.current_user().id =>
        {
            bot.disconnected().await;
        }
        _ => {}
    }
    Ok(())
}

async fn press_button(
    ctx: &serenity::all::Context,
    component: &ComponentInteraction,
    bot: &Arc<Bot>,
) -> Result<(), Error> {
    if component.guild_id != Some(bot.guild) {
        return Ok(());
    }
    let Some(action) = Action::from_button(&component.data.custom_id) else {
        return Ok(());
    };
    component.defer_ephemeral(ctx).await?;
    let reply = bot.perform(action, component.user.id).await;
    component
        .edit_response(ctx, EditInteractionResponse::new().content(reply))
        .await?;
    Ok(())
}

async fn handle_error(error: FrameworkError<'_, Arc<Bot>, Error>) {
    let result = match error {
        FrameworkError::MissingUserPermissions { ctx, .. } => {
            let reply = poise::CreateReply::default()
                .content("คำสั่งนี้ใช้ได้เฉพาะแอดมิน")
                .ephemeral(true);
            ctx.send(reply).await.map(drop)
        }
        // รายละเอียดอยู่ใน log เท่านั้น ไม่ส่งให้ผู้ใช้
        FrameworkError::Command { ctx, error, .. } => {
            tracing::error!("/{}: {error}", ctx.command().name);
            Ok(())
        }
        error => poise::builtins::on_error(error).await,
    };
    if let Err(error) = result {
        tracing::error!("report error: {error}");
    }
}
