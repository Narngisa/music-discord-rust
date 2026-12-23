# ติดตั้งบน Alpine Linux 3.25 (aarch64)

คู่มือนี้ใช้กับ `alpine-virt-3.25.0-aarch64.iso` บนเครื่องหรือ VM แบบ ARM 64-bit (UEFI) แนะนำ RAM 2 GB และดิสก์ 10 GB ขึ้นไป เพราะต้อง build Rust ในเครื่อง

คำสั่งที่ระบุว่า **root** ให้รันหลังเข้าเป็น root ด้วย `su -` ส่วนคำสั่งอื่นรันด้วยผู้ใช้ธรรมดา

## 1. ดาวน์โหลด ISO

รันบนเครื่องที่ใช้อยู่:

```bash
BASE=https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/aarch64
curl -fLO "$BASE/alpine-virt-3.25.0-aarch64.iso"
curl -fLO "$BASE/alpine-virt-3.25.0-aarch64.iso.sha256"
sha256sum -c alpine-virt-3.25.0-aarch64.iso.sha256
```

ต้องขึ้น `OK` ก่อนนำไปบูต

## 2. ติดตั้ง Alpine ลงดิสก์

บูตจาก ISO เข้าด้วยชื่อ `root` (ไม่มีรหัสผ่าน) แล้วรัน:

```sh
setup-alpine
```

ตอบตามที่ถาม โดยข้อสำคัญคือ:

- **User**: สร้างผู้ใช้ธรรมดา เช่น `bot` ไว้รันบอท
- **SSH server**: `openssh`
- **Disk**: เลือกดิสก์ของ VM เช่น `vda` แล้วเลือก `sys` ข้อมูลเดิมในดิสก์นั้นจะถูกลบทั้งหมด

ถ้าไม่เลือก `sys` ระบบจะทำงานจาก RAM และไฟล์ที่ไม่ได้บันทึกจะหายเมื่อรีบูต

เสร็จแล้วรัน `poweroff` ถอด ISO ออก แล้วเปิดเครื่องใหม่

## 3. ติดตั้งโปรแกรม

รันด้วย **root** บรรทัดแรกเปิด repository `community` ซึ่งมี yt-dlp และ Deno:

```sh
setup-apkrepos -o
apk update
apk upgrade
apk add build-base cargo rust-clippy rustfmt cmake pkgconf opus-dev yt-dlp deno
```

- **build-base**, **cargo** และ **cmake** ใช้ build บอท
- **opus-dev** และ **pkgconf** ใช้กับระบบเสียงของ Discord
- **yt-dlp** และ **Deno** ใช้ดึงเสียงจาก YouTube

ออกจาก root ด้วย `exit` แล้วตรวจว่าติดตั้งครบ:

```sh
cargo --version
yt-dlp --version
deno --version
pkg-config --modversion opus
```

## 4. ย้ายโปรเจกต์เข้าเครื่อง

ดู IP ของ Alpine ด้วย `ip addr` แล้วรันคำสั่งนี้ **บนเครื่องเดิม ในโฟลเดอร์โปรเจกต์** โดยแก้ `bot@IP` ให้ตรง:

```bash
tar --exclude=./target --exclude=./data --exclude=./.env --exclude=./.git -cf - . \
  | ssh bot@IP 'mkdir -p discord-bot && tar -xf - -C discord-bot'
```

ห้ามคัดลอก `target` จากเครื่องอื่น เพราะไฟล์ที่ build บน Arch ใช้บน Alpine ไม่ได้ คำสั่งนี้ไม่คัดลอก `.env` และ `data` ด้วย จึงต้องตั้งค่า token ใหม่ และคิวกับห้องเพลงที่จำไว้จะไม่ตามมา

## 5. ตั้งค่า

[ตั้งค่าบอทใน Discord](discord-setup.md) ให้เสร็จก่อน แล้วรันบน Alpine:

```sh
cd ~/discord-bot
[ -e .env ] || cp .env.example .env
chmod 600 .env
vi .env
```

ใส่ `TOKEN` และ `GUILD_ID` ใน `vi` กด `i` เพื่อพิมพ์ แล้วกด `Esc` พิมพ์ `:wq` และกด Enter เพื่อบันทึก

การปรับ `config.json` เหมือนกับใน [คู่มือ Arch Linux](installation.md#ปรับแต่งด้วย-configjson-ไม่บังคับ)

## 6. รัน

ปิดบอทบนเครื่องเดิมก่อน เพื่อไม่ให้บอทตัวเดียวกันทำงานสองเครื่อง แล้วรันจากโฟลเดอร์โปรเจกต์:

```sh
cd ~/discord-bot
cargo run --release
```

ครั้งแรกใช้เวลานานเพราะต้อง build ทั้งหมด เมื่อเห็น `logged in as ...` แปลว่าพร้อมใช้

กด `Ctrl+C` เพื่อปิด ต้องเปิด terminal หรือ SSH ค้างไว้ และต้องรันใหม่เองหลังรีบูต

## อัปเดต

รันด้วย **root** แล้วรีสตาร์ตบอท:

```sh
apk update
apk upgrade
```

ถ้าเพลงยังเล่นไม่ได้ yt-dlp ใน Alpine 3.25 อาจเก่ากว่าที่ YouTube ต้องการ ให้ใช้รุ่นล่าสุดจาก PyPI แทน:

```sh
# root
apk del yt-dlp
apk add pipx ffmpeg deno
```

```sh
# ผู้ใช้ที่รันบอท
pipx install "yt-dlp[default]"
export PATH="$HOME/.local/bin:$PATH"
yt-dlp --version
```

ใส่บรรทัด `export PATH=...` ใน `~/.profile` ด้วย เพื่อให้ใช้ได้หลังเข้าเครื่องใหม่ ครั้งต่อไปอัปเดตด้วย `pipx upgrade yt-dlp`

## แก้ปัญหาบน Alpine

| อาการ | วิธีแก้ |
| --- | --- |
| `apk` หา `yt-dlp` หรือ `deno` ไม่เจอ | repository `community` ยังไม่เปิด รัน `setup-apkrepos -o` แล้ว `apk update` ด้วย root |
| build แล้วขึ้น `linker 'cc' not found` | รัน `apk add build-base` ด้วย root |
| build ไม่ผ่านที่ `libopus_sys` | รัน `apk add opus-dev pkgconf cmake` ด้วย root |
| build แล้วถูก `Killed` | RAM ไม่พอ เพิ่ม RAM ของ VM หรือใช้ `cargo run --release -j 1` |
| ไฟล์หายหลังรีบูต | ติดตั้งแบบไม่ใช่ `sys` ให้ทำข้อ 2 ใหม่ |

อาการอื่นดูที่ [แก้ปัญหาที่พบบ่อย](troubleshooting.md)
