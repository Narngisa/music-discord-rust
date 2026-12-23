use std::{collections::HashMap, env};

use serenity::all::GuildId;

pub struct Config {
    pub token: String,
    pub guilds: Vec<GuildId>,
}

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
    let guilds = get("GUILD_ID")
        .and_then(|ids| parse_guilds(&ids))
        .ok_or("GUILD_ID ใน .env ต้องเป็น ID ของ server (ตัวเลข) ถ้ามีหลาย server ให้คั่นด้วย ,")?;
    Ok(Config { token, guilds })
}

fn parse_guilds(ids: &str) -> Option<Vec<GuildId>> {
    let mut guilds = Vec::new();
    for id in ids.split(',') {
        let id = id.trim().parse().ok().filter(|&id: &u64| id != 0)?;
        let guild = GuildId::new(id);
        if !guilds.contains(&guild) {
            guilds.push(guild);
        }
    }
    Some(guilds)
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
        assert_eq!(config.token, "abc");
        assert_eq!(config.guilds, [GuildId::new(123)]);
        for (token, guild) in [("", "123"), ("abc", "0"), ("abc", "server"), ("abc", "")] {
            assert!(read(token, guild).is_err());
        }
        assert!(parse(|_| None).is_err());
    }

    #[test]
    fn reads_many_servers_in_order_without_repeats() {
        let config = read("abc", "30, 10,30,20").ok().unwrap();
        assert_eq!(config.guilds, [30, 10, 20].map(GuildId::new));
        for guilds in ["10,", ",10", "10,,20", "10,0", "10,server", "10 20"] {
            assert!(read("abc", guilds).is_err(), "{guilds}");
        }
    }
}
