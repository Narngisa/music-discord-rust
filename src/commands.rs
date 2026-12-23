//! คำสั่ง slash ทั้งหมด คำตอบเห็นเฉพาะคนสั่ง ห้องจะได้ไม่รก

use std::sync::Arc;

use crate::{
    bot::Bot,
    links,
    panel::{Action, Reply},
    player::LoopMode,
};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
type Context<'a> = poise::Context<'a, Arc<Bot>, Error>;

pub fn all() -> Vec<poise::Command<Arc<Bot>, Error>> {
    vec![
        setmusicroom(),
        play(),
        pause(),
        resume(),
        skip(),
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
    let embed = ctx.data().embed(reply);
    ctx.send(poise::CreateReply::default().embed(embed).ephemeral(true))
        .await?;
    Ok(())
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
            Reply::error("สร้างห้องเพลงไม่ได้ ตรวจสิทธิ์ของบอทตามคู่มือ")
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
        None => Reply::warning("ใช้ได้เฉพาะลิงก์ YouTube"),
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
    fn registers_exactly_the_documented_commands() {
        let names: Vec<_> = all().into_iter().map(|command| command.name).collect();
        assert_eq!(
            names,
            [
                "setmusicroom",
                "play",
                "pause",
                "resume",
                "skip",
                "stop",
                "queue",
                "nowplaying",
                "loop",
                "volume",
                "help",
            ]
        );
    }

    #[test]
    fn only_setmusicroom_requires_admin() {
        use serenity::all::Permissions;
        for command in all() {
            let expected = if command.name == "setmusicroom" {
                Permissions::ADMINISTRATOR
            } else {
                Permissions::empty()
            };
            assert_eq!(command.required_permissions, expected, "{}", command.name);
        }
    }
}
