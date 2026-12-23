//! คำสั่ง slash ทั้งหมด คำตอบเห็นเฉพาะคนสั่ง ห้องจะได้ไม่รก

use std::sync::Arc;

use crate::{
    bot::Bot,
    links,
    messages::Msg,
    panel::{Action, Reply},
    player::LoopMode,
    settings::Settings,
};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
type Context<'a> = poise::Context<'a, Arc<Bot>, Error>;

/// คำสั่งทั้งหมด โดยใช้ชื่อและคำอธิบายตาม `config.json`
pub fn all(settings: &Settings) -> Vec<poise::Command<Arc<Bot>, Error>> {
    let mut commands = defaults();
    for command in &mut commands {
        let about = Msg::from_key(&format!("about_{}", command.name));
        command.description = about.map(|message| settings.text(message, &[]).into());
        for parameter in &mut command.parameters {
            let about = Msg::from_key(&format!("param_{}", parameter.name));
            parameter.description = about.map(|message| settings.text(message, &[]).into());
        }
        if command.name == "loop" {
            for (choice, mode) in command.parameters[0]
                .choices
                .to_mut()
                .iter_mut()
                .zip(LoopMode::ALL)
            {
                choice.name = settings.loop_name(mode).into();
            }
        }
        let name = settings.command(&command.name).to_owned();
        command.qualified_name = name.clone().into();
        command.name = name.into();
    }
    commands
}

fn defaults() -> Vec<poise::Command<Arc<Bot>, Error>> {
    vec![
        setmusicroom(),
        play(),
        pause(),
        resume(),
        skip(),
        previous(),
        stop(),
        queue(),
        nowplaying(),
        loop_mode(),
        volume(),
        help(),
    ]
}

async fn perform(ctx: Context<'_>, action: Action) -> Result<(), Error> {
    ctx.defer_ephemeral().await?;
    let reply = ctx.data().perform(action, ctx.author().id).await;
    send(ctx, reply).await
}

async fn send(ctx: Context<'_>, reply: Reply) -> Result<(), Error> {
    ctx.send(private(ctx.data(), reply)).await?;
    Ok(())
}

/// คำตอบที่เห็นเฉพาะคนสั่ง
pub fn private(bot: &Bot, reply: Reply) -> poise::CreateReply {
    let (embed, file) = bot.embed(reply);
    let message = poise::CreateReply::default().embed(embed).ephemeral(true);
    match file {
        Some(file) => message.attachment(file),
        None => message,
    }
}

/// สร้างห้องเพลงพร้อม Embed และปุ่ม (เฉพาะแอดมิน)
#[poise::command(
    slash_command,
    guild_only,
    default_member_permissions = "ADMINISTRATOR",
    required_permissions = "ADMINISTRATOR"
)]
async fn setmusicroom(ctx: Context<'_>) -> Result<(), Error> {
    ctx.defer_ephemeral().await?;
    let reply = match ctx.data().set_music_room().await {
        Ok(reply) => reply,
        Err(error) => {
            tracing::error!("set music room: {error}");
            Reply::error(ctx.data().settings.text(Msg::RoomFailed, &[]))
        }
    };
    send(ctx, reply).await
}

/// เล่นหรือต่อคิวจากลิงก์ YouTube หรือ playlist
#[poise::command(slash_command, guild_only)]
async fn play(
    ctx: Context<'_>,
    #[description = "ลิงก์ YouTube หรือ playlist"] url: String,
) -> Result<(), Error> {
    ctx.defer_ephemeral().await?;
    let reply = match links::find_link(&url) {
        None => Reply::warning(ctx.data().settings.text(Msg::OnlyYoutube, &[])),
        Some(link) => {
            ctx.data()
                .play(&link, ctx.author().id, ctx.channel_id())
                .await
        }
    };
    send(ctx, reply).await
}

/// หยุดเพลงชั่วคราว
#[poise::command(slash_command, guild_only)]
async fn pause(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Pause).await
}

/// เล่นต่อจากจุดที่หยุดไว้
#[poise::command(slash_command, guild_only)]
async fn resume(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Resume).await
}

/// ข้ามไปเพลงถัดไป
#[poise::command(slash_command, guild_only)]
async fn skip(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Skip).await
}

/// กลับไปเพลงก่อนหน้า
#[poise::command(slash_command, guild_only)]
async fn previous(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Previous).await
}

/// หยุดเพลง ล้างคิว และออกจากห้องเสียง
#[poise::command(slash_command, guild_only)]
async fn stop(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Stop).await
}

/// แสดงคิวเพลงถัดไป
#[poise::command(slash_command, guild_only)]
async fn queue(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Queue).await
}

/// แสดงเพลงที่กำลังเล่นอยู่
#[poise::command(slash_command, guild_only)]
async fn nowplaying(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::NowPlaying).await
}

#[derive(Clone, Copy, poise::ChoiceParameter)]
enum LoopChoice {
    #[name = "off"]
    Off,
    #[name = "track"]
    Track,
    #[name = "queue"]
    Queue,
}

/// เลือกโหมดเล่นซ้ำ
#[poise::command(slash_command, guild_only, rename = "loop")]
async fn loop_mode(
    ctx: Context<'_>,
    #[description = "off, track หรือ queue"] mode: LoopChoice,
) -> Result<(), Error> {
    let mode = match mode {
        LoopChoice::Off => LoopMode::Off,
        LoopChoice::Track => LoopMode::Track,
        LoopChoice::Queue => LoopMode::Queue,
    };
    perform(ctx, Action::Loop(mode)).await
}

/// ปรับระดับเสียง 0-100
#[poise::command(slash_command, guild_only)]
async fn volume(
    ctx: Context<'_>,
    #[description = "ระดับเสียง 0-100"]
    #[min = 0]
    #[max = 100]
    level: u8,
) -> Result<(), Error> {
    perform(ctx, Action::SetVolume(level)).await
}

/// แสดงคู่มือการใช้งาน
#[poise::command(slash_command, guild_only)]
async fn help(ctx: Context<'_>) -> Result<(), Error> {
    perform(ctx, Action::Help).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_names_match_the_settings_keys() {
        let names: Vec<_> = defaults().into_iter().map(|command| command.name).collect();
        assert_eq!(names, crate::settings::COMMANDS);
    }

    #[test]
    fn only_setmusicroom_requires_admin() {
        use serenity::all::Permissions;
        for command in defaults() {
            let expected = if command.name == "setmusicroom" {
                Permissions::ADMINISTRATOR
            } else {
                Permissions::empty()
            };
            assert_eq!(command.required_permissions, expected, "{}", command.name);
        }
    }

    #[test]
    fn names_and_descriptions_come_from_settings() {
        let settings: Settings = serde_json::from_str(
            r#"{"commands": {"loop": "วน"},
                "messages": {"about_loop": "เล่นวน", "param_mode": "แบบ", "loop_off": "ปิด"}}"#,
        )
        .unwrap();
        let commands = all(&settings);
        for command in &commands {
            assert!(command.description.is_some(), "{}", command.name);
            for parameter in &command.parameters {
                assert!(parameter.description.is_some(), "{}", parameter.name);
            }
        }
        let command = commands
            .iter()
            .find(|command| command.name == "วน")
            .unwrap();
        assert_eq!(command.description.as_deref(), Some("เล่นวน"));
        let mode = &command.parameters[0];
        assert_eq!(mode.description.as_deref(), Some("แบบ"));
        let choices: Vec<_> = mode.choices.iter().map(|choice| &*choice.name).collect();
        assert_eq!(choices, ["ปิด", "track", "queue"]);
    }
}
