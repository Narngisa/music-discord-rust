mod audio;
mod bot;
mod commands;
mod config;
mod images;
mod links;
mod messages;
mod panel;
mod player;
mod settings;
mod store;
mod voice_rules;
mod ytdlp;

use std::{path::Path, process::ExitCode, sync::Arc};

use poise::FrameworkError;
use serenity::all::{
    ActionRowComponent, Client, Command, ComponentInteraction, ComponentInteractionDataKind,
    CreateInteractionResponse, CreateInteractionResponseFollowup, FullEvent, GatewayIntents,
    GuildId, Interaction, ModalInteraction,
};
use songbird::{SerenityInit, Songbird};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::OnceCell,
};
use tracing_subscriber::EnvFilter;

use crate::{
    bot::{Bot, Bots},
    commands::Error,
    messages::Msg,
    panel::{Action, Press, Reply},
    settings::Settings,
    store::Store,
};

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
    let settings = match Settings::load(Path::new(settings::FILE)) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("{} ไม่ถูกต้อง: {error}", settings::FILE);
            return ExitCode::FAILURE;
        }
    };
    let stores = match store::open_all(Path::new(store::FOLDER), &config.guilds) {
        Ok(stores) => stores,
        Err(error) => {
            eprintln!("เปิดฐานข้อมูลไม่ได้: {error}");
            return ExitCode::FAILURE;
        }
    };
    match run(config, settings, stores).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(
    config: config::Config,
    settings: Settings,
    stores: Vec<(GuildId, Store)>,
) -> Result<(), Error> {
    let settings = Arc::new(settings);
    let voice = Songbird::serenity();
    let running_bots = Arc::new(OnceCell::<Bots>::new());

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(&settings),
            command_check: Some(|ctx| {
                Box::pin(async move { Ok(commands::find_bot(ctx).is_some()) })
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
            let running_bots = running_bots.clone();
            move |ctx, ready, framework| {
                Box::pin(async move {
                    let commands = &framework.options().commands;
                    let mut bots = Bots::new();
                    for (guild, store) in stores {
                        if let Err(error) =
                            poise::builtins::register_in_guild(ctx, commands, guild).await
                        {
                            tracing::error!(
                                "skip server {guild} (check GUILD_ID and the bot invite): {error}"
                            );
                            continue;
                        }
                        let bot =
                            Bot::start(ctx.clone(), guild, voice.clone(), settings.clone(), store)?;
                        bots.insert(guild, bot);
                    }
                    if bots.is_empty() {
                        return Err("no server in GUILD_ID is usable".into());
                    }
                    match Command::set_global_commands(ctx, Vec::new()).await {
                        Ok(_) => tracing::info!("cleared global commands"),
                        Err(error) => tracing::warn!("clear global commands: {error}"),
                    }
                    tracing::info!("logged in as {} in {} servers", ready.user.name, bots.len());
                    let _ = running_bots.set(bots.clone());
                    Ok(bots)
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
        for bot in running_bots.get().into_iter().flat_map(Bots::values) {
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
    bots: &Bots,
) -> Result<(), Error> {
    let find = |guild: Option<GuildId>| bots.get(&guild?);
    match event {
        FullEvent::Message { new_message } => {
            if let Some(bot) = find(new_message.guild_id) {
                bot.room_message(new_message).await;
            }
        }
        FullEvent::InteractionCreate {
            interaction: Interaction::Component(component),
        } => {
            if let Some(bot) = find(component.guild_id) {
                press_component(ctx, component, bot).await?;
            }
        }
        FullEvent::InteractionCreate {
            interaction: Interaction::Modal(modal),
        } => {
            if let Some(bot) = find(modal.guild_id) {
                submit_popup(ctx, modal, bot).await?;
            }
        }
        FullEvent::VoiceStateUpdate { new, .. }
            if new.channel_id.is_none() && new.user_id == ctx.cache.current_user().id =>
        {
            if let Some(bot) = find(new.guild_id) {
                bot.disconnected().await;
            }
        }
        _ => {}
    }
    Ok(())
}

async fn press_component(
    ctx: &serenity::all::Context,
    component: &ComponentInteraction,
    bot: &Arc<Bot>,
) -> Result<(), Error> {
    let value = match &component.data.kind {
        ComponentInteractionDataKind::StringSelect { values } => values.first(),
        _ => None,
    };
    let Some(press) = Press::parse(&component.data.custom_id, value.map(String::as_str)) else {
        return Ok(());
    };
    let user = component.user.id;

    if press == Press::VolumePopup && bot.check_control(user).is_ok() {
        let popup = panel::volume_popup(bot.volume_now(), &bot.settings);
        component
            .create_response(ctx, CreateInteractionResponse::Modal(popup))
            .await?;
        return Ok(());
    }

    component
        .create_response(ctx, CreateInteractionResponse::Acknowledge)
        .await?;
    let problem = match press {
        Press::Do(action) => bot.press(action, user).await,
        Press::Open(view) => bot.open(view, user).await,
        Press::VolumePopup => bot.check_control(user).err(),
    };
    if let Some(problem) = problem {
        component
            .create_followup(ctx, private(bot, problem))
            .await?;
    }
    Ok(())
}

async fn submit_popup(
    ctx: &serenity::all::Context,
    modal: &ModalInteraction,
    bot: &Arc<Bot>,
) -> Result<(), Error> {
    if modal.data.custom_id != panel::VOLUME_POPUP {
        return Ok(());
    }
    modal
        .create_response(ctx, CreateInteractionResponse::Acknowledge)
        .await?;
    let text = modal
        .data
        .components
        .iter()
        .flat_map(|row| &row.components)
        .find_map(|component| match component {
            ActionRowComponent::InputText(input) => input.value.as_deref(),
            _ => None,
        });
    let problem = match text.and_then(panel::parse_volume) {
        Some(volume) => bot.press(Action::SetVolume(volume), modal.user.id).await,
        None => Some(Reply::warning(bot.settings.text(Msg::VolumeInvalid, &[]))),
    };
    if let Some(problem) = problem {
        modal.create_followup(ctx, private(bot, problem)).await?;
    }
    Ok(())
}

fn private(bot: &Bot, reply: Reply) -> CreateInteractionResponseFollowup {
    let (embed, file) = bot.embed(reply);
    CreateInteractionResponseFollowup::new()
        .embed(embed)
        .files(file)
        .ephemeral(true)
}

async fn handle_error(error: FrameworkError<'_, Bots, Error>) {
    let result = match error {
        FrameworkError::Setup { error, .. } => {
            tracing::error!("setup: {error}");
            std::process::exit(1);
        }
        FrameworkError::MissingUserPermissions { ctx, .. } => {
            let Some(bot) = commands::find_bot(ctx) else {
                return;
            };
            let text = bot.settings.text(Msg::AdminOnly, &[]);
            let reply = commands::private(bot, Reply::warning(text));
            ctx.send(reply).await.map(drop)
        }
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
