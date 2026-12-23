# ตั้งค่าบอทใน Discord

## 1. สร้างบอท

1. เปิด [Discord Developer Portal](https://discord.com/developers/applications) แล้วสร้าง application
2. ไปที่หน้า **Bot** กด **Reset Token** แล้วใส่ค่าที่ได้ใน `TOKEN` ของ `.env`
3. ในหน้าเดียวกัน เปิด **Message Content Intent** แล้วบันทึก ถ้าไม่เปิดบอทจะเชื่อมต่อไม่ได้

ถ้า token หลุด ให้กด **Reset Token** ทันที token เดิมจะใช้ไม่ได้อีก

## 2. เชิญบอทเข้า server

เปิดลิงก์นี้ โดยแทน `APPLICATION_ID` ด้วยค่าจากหน้า **General Information**:

```text
https://discord.com/oauth2/authorize?client_id=APPLICATION_ID&scope=bot%20applications.commands&permissions=3238928
```

| สิทธิ์ | ใช้ทำอะไร |
| --- | --- |
| View Channels, Read Message History | เห็นห้องและหา Embed เดิม |
| Send Messages, Embed Links | ส่ง Embed และข้อความแจ้งเตือน |
| Manage Messages | ลบข้อความในห้องเพลง |
| Manage Channels | สร้างห้องเพลง |
| Connect, Speak | เข้าห้องเสียงและเล่นเพลง |

ถ้าห้องไหนตั้งสิทธิ์เฉพาะไว้ ให้เพิ่มสิทธิ์ของบอทในห้องนั้นด้วย

## 3. หา GUILD_ID

1. ใน Discord เปิด **User Settings > Advanced > Developer Mode**
2. คลิกขวาที่ชื่อ server เลือก **Copy Server ID**
3. ใส่ค่าใน `GUILD_ID` ของ `.env`

ถ้าใช้หลาย server ให้เชิญบอทเข้าทุก server แล้วคั่น ID ด้วยจุลภาคโดยไม่เว้นวรรค:

```text
GUILD_ID=111111111111111111,222222222222222222
```

แต่ละ server มีคิว ห้องเพลง และระดับเสียงแยกกัน

จากนั้นรันบอท แล้วให้แอดมินของแต่ละ server ใช้ `/setmusicroom`
