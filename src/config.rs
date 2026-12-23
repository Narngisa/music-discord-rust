//! อ่าน `TOKEN` และ `GUILD_ID` จาก environment หรือ `.env`

use std::{collections::HashMap, env};

use serenity::all::GuildId;

// ไม่ derive Debug เพื่อไม่ให้ token หลุดไปใน log
pub struct Config {
    pub token: String,
    pub guild: GuildId,
}

/// ไม่ใส่ค่าจาก `.env` ลงใน environment ของโปรเซส yt-dlp จึงไม่ได้รับ token ไปด้วย
pub fn load() -> Result<Config, &'static str> {
    let file: HashMap<_, _> = match dotenvy::dotenv_iter() {
        Ok(values) => values
            .collect::<Result<_, _>>()
            .map_err(|_| "ไฟล์ .env มีรูปแบบไม่ถูกต้อง")?,
        Err(error) if error.not_found() => HashMap::new(),
        Err(_) => return Err("อ่านไฟล์ .env ไม่ได้"),
    };
    parse(|name| env::var(name).ok().or_else(|| file.get(name).cloned()))
}

fn parse(get: impl Fn(&str) -> Option<String>) -> Result<Config, &'static str> {
    let token = get("TOKEN")
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty())
        .ok_or("ยังไม่ได้ตั้งค่า TOKEN ใน .env")?;
    let guild = get("GUILD_ID")
        .and_then(|id| id.trim().parse().ok())
        .filter(|&id: &u64| id != 0)
        .ok_or("GUILD_ID ใน .env ต้องเป็น ID ของ server (ตัวเลข)")?;
    Ok(Config {
        token,
        guild: GuildId::new(guild),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(token: &str, guild: &str) -> Result<Config, &'static str> {
        parse(|name| match name {
            "TOKEN" => Some(token.into()),
            "GUILD_ID" => Some(guild.into()),
            _ => None,
        })
    }

    #[test]
    fn validates_both_values() {
        let config = read(" abc ", "123").ok().unwrap();
        assert_eq!((config.token.as_str(), config.guild.get()), ("abc", 123));
        for (token, guild) in [("", "123"), ("abc", "0"), ("abc", "server"), ("abc", "")] {
            assert!(read(token, guild).is_err());
        }
        assert!(parse(|_| None).is_err());
    }
}
