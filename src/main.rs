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
    Interaction, ModalInteraction,
};
use songbird::{SerenityInit, Songbird};
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::OnceCell,
};
use tracing_subscriber::EnvFilter;

use crate::{
    bot::Bot,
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
    let store = match Store::open(Path::new(store::FILE)) {
        Ok(store) => store,
        Err(error) => {
            eprintln!("เปิดฐานข้อมูล {} ไม่ได้: {error}", store::FILE);
            return ExitCode::FAILURE;
        }
    };
    match run(config, settings, store).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(config: config::Config, settings: Settings, store: Store) -> Result<(), Error> {
    let guild = config.guild;
    let voice = Songbird::serenity();
    let running_bot = Arc::new(OnceCell::<Arc<Bot>>::new());

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(&settings),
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
                    // บอทใช้คำสั่งเฉพาะใน server เดียว คำสั่ง global ที่ค้างอยู่จึงเป็นของเก่าเสมอ
                    match Command::set_global_commands(ctx, Vec::new()).await {
                        Ok(_) => tracing::info!("cleared global commands"),
                        Err(error) => tracing::warn!("clear global commands: {error}"),
                    }
                    tracing::info!("logged in as {}", ready.user.name);
                    let bot = Bot::start(ctx.clone(), guild, voice, settings, store)?;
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
        } => press_component(ctx, component, bot).await?,
        FullEvent::InteractionCreate {
            interaction: Interaction::Modal(modal),
        } => submit_popup(ctx, modal, bot).await?,
        FullEvent::VoiceStateUpdate { new, .. }
            if new.channel_id.is_none() && new.user_id == ctx.cache.current_user().id =>
        {
            bot.disconnected().await;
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
    if component.guild_id != Some(bot.guild) {
        return Ok(());
    }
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
    if modal.guild_id != Some(bot.guild) || modal.data.custom_id != panel::VOLUME_POPUP {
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

/// ข้อความที่เห็นเฉพาะคนกด
fn private(bot: &Bot, reply: Reply) -> CreateInteractionResponseFollowup {
    let (embed, file) = bot.embed(reply);
    CreateInteractionResponseFollowup::new()
        .embed(embed)
        .files(file)
        .ephemeral(true)
}

async fn handle_error(error: FrameworkError<'_, Arc<Bot>, Error>) {
    let result = match error {
        // poise ไม่ลอง setup ใหม่ ถ้าไม่ปิดโปรแกรม บอทจะออนไลน์แต่ไม่ตอบอะไรเลย
        FrameworkError::Setup { error, .. } => {
            tracing::error!("setup (check GUILD_ID and the bot invite): {error}");
            std::process::exit(1);
        }
        FrameworkError::MissingUserPermissions { ctx, .. } => {
            let text = ctx.data().settings.text(Msg::AdminOnly, &[]);
            let reply = commands::private(ctx.data(), Reply::warning(text));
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
