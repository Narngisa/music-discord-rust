# ติดตั้งบน Arch Linux

## 1. ติดตั้งโปรแกรม

```bash
sudo pacman -Syu --needed base-devel rustup yt-dlp deno cmake opus
rustup default stable
rustup component add rust-analyzer clippy rustfmt
```

- **yt-dlp** ดึงข้อมูลและเสียงจาก YouTube
- **Deno** ใช้รัน JavaScript ที่ yt-dlp ต้องใช้กับ YouTube
- **opus** และ **cmake** ใช้กับระบบเสียงของ Discord

ตรวจว่าติดตั้งครบ:

```bash
rustc --version
yt-dlp --version
deno --version
```

## 2. ตั้งค่า

[ตั้งค่าบอทใน Discord](discord-setup.md) ให้เสร็จก่อน แล้วรันในโฟลเดอร์โปรเจกต์:

```bash
cp -n .env.example .env
chmod 600 .env
```

แก้ `.env` ให้มีสองค่านี้:

- `TOKEN`: token ของบอท ห้ามส่งให้ใครหรือใส่ใน git
- `GUILD_ID`: ID ของ server

ถ้ามี `.env` เดิมที่ใช้ชื่อ `DISCORD_TOKEN` ให้เปลี่ยนชื่อเป็น `TOKEN`

### ปรับแต่งด้วย `config.json` (ไม่บังคับ)

| ค่า | ความหมาย | ค่าเริ่มต้น |
| --- | --- | --- |
| `room_name` | ชื่อห้องเพลง Discord จะใช้ตัวเล็กและแทนช่องว่างด้วยขีด | `music-room` |
| `room_topic` | คำอธิบายห้อง | วางลิงก์ YouTube เพื่อเพิ่มเพลง |
| `embed_color` | สีปกติของ Embed แบบ `#RRGGBB` | `#5865F2` |
| `default_volume` | ระดับเสียงเมื่อเปิดบอท 0-100 | `50` |
| `playlist_limit` | จำนวนเพลงสูงสุดต่อ playlist 1-100 | `20` |
| `idle_seconds` | เวลาว่างก่อนออกจากห้องเสียง (วินาที) | `120` |
| `notice_seconds` | เวลาที่คำเตือนในห้องเพลงแสดงอยู่ 1-300 วินาที | `8` |

ค่าที่ไม่ได้ใส่จะใช้ค่าเริ่มต้น แก้แล้วต้องรีสตาร์ตบอท ถ้าแก้ชื่อหรือคำอธิบายห้อง ให้ใช้ `/setmusicroom` อีกครั้งด้วย ห้ามใส่ token ในไฟล์นี้

## 3. รัน

รันจากโฟลเดอร์โปรเจกต์ทุกครั้ง เพราะบอทอ่าน `.env`, `config.json` และเก็บ `data/panel.json` จากโฟลเดอร์ที่รัน

```bash
cargo run --release
```

เมื่อเห็น `logged in as ...` แปลว่าพร้อมใช้ กด `Ctrl+C` เพื่อปิด บอทจะออกจากห้องเสียงก่อนปิด

## ตรวจโค้ด

```bash
cargo clippy --all-targets
cargo test
cargo test -- --ignored   # ดึงเสียงจาก YouTube จริง ต้องต่ออินเทอร์เน็ต
```
