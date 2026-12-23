# แก้ปัญหาที่พบบ่อย

ดูข้อความใน terminal ที่รันบอทก่อน ถ้าต้องการรายละเอียดเพิ่ม:

```bash
RUST_LOG=info,discord_bot=debug,songbird=debug cargo run --release
```

## เพลงเล่นไม่ได้ทั้งที่เคยเล่นได้

YouTube เปลี่ยนระบบบ่อย ให้อัปเดต yt-dlp และ Deno ก่อน แล้วรีสตาร์ตบอท:

```bash
sudo pacman -Syu
```

ทดสอบ yt-dlp โดยไม่ผ่านบอท:

```bash
yt-dlp -F "https://www.youtube.com/watch?v=jNQXAC9IVRw"
```

ถ้าคำสั่งนี้ไม่ผ่าน ปัญหาอยู่ที่ yt-dlp หรือเครือข่าย ไม่ใช่ตัวบอท

## `403 Forbidden` ใน log

YouTube ปฏิเสธการโหลดเสียง บอทรอตามเวลาที่ YouTube กำหนดและลองใหม่ให้หนึ่งครั้ง ถ้ายังเจอทุกเพลง ให้อัปเดต yt-dlp แล้วรีสตาร์ตบอท

## อาการอื่น

| อาการ | วิธีแก้ |
| --- | --- |
| `ยังไม่ได้ตั้งค่า TOKEN` | รันจากโฟลเดอร์โปรเจกต์ และตรวจว่า `.env` ใช้ชื่อ `TOKEN` |
| `config.json ไม่ถูกต้อง` | แก้ค่าตามข้อความที่แจ้ง ดูค่าที่ใช้ได้ใน [คู่มือติดตั้ง](installation.md) |
| ขึ้น `Disallowed intents` หรือเชื่อมต่อแล้วหลุดทันที | เปิด Message Content Intent ใน Developer Portal |
| ไม่เห็นคำสั่งใน Discord | ตรวจ `GUILD_ID` เชิญบอทด้วย scope `applications.commands` แล้วกด `Ctrl+R` ใน Discord |
| เห็นคำสั่งเก่าหรือคำสั่งซ้ำ | รีสตาร์ตบอท บอทจะล้าง global command ทุกครั้งที่เปิด แล้วกด `Ctrl+R` ใน Discord |
| `/setmusicroom` สร้างห้องไม่ได้ | ตรวจสิทธิ์ Manage Channels, Send Messages และ Embed Links |
| ข้อความในห้องเพลงไม่ถูกลบ | ตรวจสิทธิ์ Manage Messages ของบอทในห้องนั้น |
| Embed หายหรือไม่อัปเดต | ใช้ `/setmusicroom` อีกครั้ง |
| เข้าห้องเสียงไม่ได้ | ตรวจสิทธิ์ Connect และ Speak และดูว่าห้องเต็มไหม |
| เข้าห้องแล้วไม่มีเสียง | ตรวจ `/volume`, ระดับเสียงของบอทใน Discord และ log |
| เรียก yt-dlp ไม่ได้ | รัน `yt-dlp --version` ด้วยผู้ใช้เดียวกับที่รันบอท |
| yt-dlp แจ้ง `Sign in to confirm you're not a bot` | YouTube จำกัด IP ของเครื่อง รอสักพักหรือเปลี่ยนเครือข่าย |

## เริ่มห้องเพลงใหม่ทั้งหมด

ปิดบอท ลบห้องเพลงใน Discord และลบ `data/panel.json` จากนั้นรันบอทแล้วใช้ `/setmusicroom`
