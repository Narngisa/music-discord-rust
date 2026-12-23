# Build จาก Arch Linux (x86_64) ไป Android (arm64)

คู่มือนี้ build บอทบน Arch Linux แล้วได้ไฟล์โปรแกรมสำหรับ Android 7 ขึ้นไปแบบ ARM 64-bit ไฟล์ที่ได้ไม่ใช่ APK ต้องรันใน [Termux](https://termux.dev)

ข้อ 1-3 รันบน **Arch** ส่วนข้อ 4-5 เข้าเครื่อง Android ผ่าน **SSH**

## 1. ติดตั้งเครื่องมือ

```bash
sudo pacman -Syu --needed base-devel rustup cmake cargo-ndk unzip openssh
rustup default stable
rustup target add aarch64-linux-android
```

- **aarch64-linux-android** คือ Rust สำหรับ Android แบบ arm64
- **cargo-ndk** ตั้งค่า compiler และ linker ของ Android ให้ cargo
- **cmake** ใช้ build ระบบเสียง Opus

## 2. ติดตั้ง Android NDK

ใช้ NDK r29 ไฟล์ประมาณ 750 MB และใช้พื้นที่เพิ่มอีกหลาย GB หลังแตกไฟล์:

```bash
mkdir -p ~/Android
cd ~/Android
curl -fLO https://dl.google.com/android/repository/android-ndk-r29-linux.zip
echo "87e2bb7e9be5d6a1c6cdf5ec40dd4e0c6d07c30b  android-ndk-r29-linux.zip" | sha1sum -c
unzip -q android-ndk-r29-linux.zip
```

`sha1sum` ต้องขึ้น `OK` ก่อนแตกไฟล์

## 3. Build

รันในโฟลเดอร์โปรเจกต์:

```bash
export ANDROID_NDK_ROOT="$HOME/Android/android-ndk-r29"
cargo ndk -t arm64-v8a -P 24 build --release --locked
```

- ต้องใช้ชื่อ `ANDROID_NDK_ROOT` เพราะ CMake ที่ build Opus หา NDK จากตัวแปรนี้ ถ้าตั้งแค่ `ANDROID_NDK_HOME` จะ build ไม่ผ่าน
- `-t arm64-v8a` คือ Android แบบ arm64 และ `-P 24` คือ Android 7 ขึ้นไป

ไฟล์ที่ได้อยู่ที่ `target/aarch64-linux-android/release/discord-bot` ตรวจชนิดไฟล์ด้วย:

```bash
file target/aarch64-linux-android/release/discord-bot
```

ต้องเห็น `ARM aarch64` และ `/system/bin/linker64` ไฟล์นี้รันบน Arch ไม่ได้

## 4. ส่งไฟล์เข้าเครื่อง Android ผ่าน SSH

ใช้กับเครื่อง Android ที่เปิด SSH ใน Termux ไว้แล้ว (พอร์ตปกติคือ `8022`) แก้ `USER` และ `IP` ให้ตรง แล้วเข้าเครื่องจาก **Arch**:

```bash
ssh -p 8022 USER@IP
```

รันใน **SSH** เพื่อติดตั้งโปรแกรมและสร้างโฟลเดอร์ แล้วออก:

```bash
pkg upgrade
pkg install ca-certificates python-yt-dlp yt-dlp-ejs deno tmux nano
mkdir -p ~/discord-bot
exit
```

- **python-yt-dlp**, **yt-dlp-ejs** และ **deno** ใช้ดึงเสียงจาก YouTube
- **tmux** ให้บอททำงานต่อหลังปิด SSH

กลับมาที่ **Arch ในโฟลเดอร์โปรเจกต์** แล้วส่งไฟล์:

```bash
scp -P 8022 target/aarch64-linux-android/release/discord-bot config.json .env.example USER@IP:discord-bot/
```

`ssh` ใช้ `-p` ตัวเล็ก แต่ `scp` ใช้ `-P` ตัวใหญ่ คำสั่งนี้ไม่ส่ง `.env` และ `data` จึงต้องใส่ token ใหม่ และคิวกับห้องเพลงที่จำไว้จะไม่ตามมา

## 5. ตั้งค่าและรันผ่าน SSH

[ตั้งค่าบอทใน Discord](discord-setup.md) ให้เสร็จก่อน เข้าเครื่องด้วย `ssh -p 8022 USER@IP` แล้วรัน:

```bash
cd ~/discord-bot
[ -e .env ] || cp .env.example .env
chmod 600 .env
nano .env
```

ใส่ `TOKEN` และ `GUILD_ID` แล้วกด `Ctrl+O`, Enter และ `Ctrl+X` เพื่อบันทึก

ปิดบอทบนเครื่องอื่นก่อน แล้วรันใน tmux:

```bash
termux-wake-lock
tmux new -s bot
./discord-bot
```

เมื่อเห็น `logged in as ...` แปลว่าพร้อมใช้

- **ปิด SSH โดยให้บอททำงานต่อ**: กด `Ctrl+B` แล้วกด `D` จากนั้นพิมพ์ `exit`
- **กลับมาดูบอท**: เข้า SSH แล้วรัน `tmux attach -t bot`
- **ปิดบอท**: กด `Ctrl+C` ใน tmux แล้วรัน `termux-wake-unlock`

ให้ปิดการจำกัดแบตเตอรี่ของ Termux ในการตั้งค่า Android ด้วย ไม่อย่างนั้นระบบอาจปิดบอทตอนปิดหน้าจอ

การปรับ `config.json` เหมือนกับใน [คู่มือ Arch Linux](installation.md#ปรับแต่งด้วย-configjson-ไม่บังคับ)

## อัปเดต

- **บอท**: build ตามข้อ 3 ใหม่ ปิดบอทใน tmux แล้วส่งเฉพาะไฟล์ `discord-bot` ด้วย `scp`
- **yt-dlp และ Deno**: เข้า SSH รัน `pkg upgrade` แล้วรีสตาร์ตบอท

## แก้ปัญหา

| อาการ | วิธีแก้ |
| --- | --- |
| `Neither the NDK or a standalone toolchain was found` | ตั้ง `ANDROID_NDK_ROOT` ตามข้อ 3 และตรวจว่าโฟลเดอร์นั้นมีอยู่จริง |
| `can't find crate for 'core'` หรือ `'std'` | รัน `rustup target add aarch64-linux-android` |
| build แล้วถูก `Killed` | RAM ไม่พอ เพิ่ม `-j 2` ท้ายคำสั่ง build |
| `Permission denied` ตอนรันบน Termux | เก็บไฟล์ใน `~/discord-bot` ไม่ใช่ `/sdcard` แล้วรัน `chmod +x discord-bot` |
| `Exec format error` | ไฟล์ผิดชนิด หรือเครื่องไม่ใช่ arm64 ตรวจด้วย `uname -m` ต้องได้ `aarch64` |
| `ssh` หรือ `scp` เชื่อมต่อไม่ได้ | เปิด Termux บนเครื่อง Android แล้วรัน `sshd` ตรวจ IP และพอร์ต `8022` |
| บอทหยุดเมื่อปิด SSH | รันบอทใน `tmux` ตามข้อ 5 |

อาการอื่นดูที่ [แก้ปัญหาที่พบบ่อย](troubleshooting.md)
