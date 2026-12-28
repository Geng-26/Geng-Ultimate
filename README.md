<div align="center">
  <img src="assets/app-icon.png" alt="Geng-Ultimate application icon / ไอคอนแอป Geng-Ultimate" width="128" />
  <h1>Geng-Ultimate</h1>
  <p><strong>A practical toolbox for Linux settings, media, and disk utilities.</strong><br />
  <strong>ชุดเครื่องมือใช้งานจริงสำหรับการตั้งค่า Linux งานสื่อ และการจัดการดิสก์</strong></p>
</div>

<p align="center">
  <a href="https://github.com/Geng-26/Geng-Ultimate">GitHub Repository / ที่เก็บซอร์สบน GitHub</a>
  &nbsp;·&nbsp;
  <a href="assets/THIRD_PARTY_NOTICES.md">Third-party notices / ประกาศซอฟต์แวร์จากบุคคลที่สาม</a>
</p>

---

## About / เกี่ยวกับโปรเจ็กต์

**Geng-Ultimate** brings useful Linux settings and everyday tools together in one desktop app built with Rust and GTK 4.

**Geng-Ultimate** รวมการตั้งค่า Linux และเครื่องมือที่ใช้ในชีวิตประจำวันไว้ในแอปเดสก์ท็อปเดียว พัฒนาด้วย Rust และ GTK 4

The project is distributed as a Flatpak bundle and currently targets **x86_64 Linux**.

โปรเจ็กต์จัดจำหน่ายในรูปแบบ Flatpak bundle และปัจจุบันรองรับ **Linux สถาปัตยกรรม x86_64**

## Features / ความสามารถ

### Linux settings and utilities / การตั้งค่าและเครื่องมือ Linux

- Detects the Linux distribution and selects package-management commands for APT, DNF, YUM, Pacman, Zypper, APK, or XBPS.

- ตรวจจับดิสทริบิวชัน Linux และเลือกคำสั่งจัดการแพ็กเกจให้เหมาะกับ APT, DNF, YUM, Pacman, Zypper, APK หรือ XBPS

- Includes system actions such as shutdown scheduling, keyboard-shortcut settings, a system-monitor launcher, cleanup tools, Wine installation, and opening Windows `.exe` files.

- มีเครื่องมือระบบ เช่น ตั้งเวลาปิดเครื่อง ตั้งค่าปุ่มลัด เปิด System Monitor เครื่องมือล้างข้อมูล ติดตั้ง Wine และเปิดไฟล์ `.exe` ของ Windows

### Media downloads and conversion / ดาวน์โหลดและแปลงไฟล์สื่อ

- Downloads supported media from a URL as MP4 video, M4A audio, or FLAC audio using the bundled `yt-dlp` tool.

- ดาวน์โหลดสื่อจาก URL เป็นวิดีโอ MP4 หรือไฟล์เสียง M4A และ FLAC ด้วยเครื่องมือ `yt-dlp` ที่รวมมาในแอป

- Converts media with FFmpeg and provides progress feedback, cancellation, and protection against overwriting an existing output file.

- แปลงไฟล์สื่อด้วย FFmpeg พร้อมแสดงความคืบหน้า ยกเลิกงานได้ และป้องกันการเขียนทับไฟล์ปลายทางที่มีอยู่แล้ว

### Disk health and data recovery / สุขภาพดิสก์และการกู้คืนข้อมูล

- Displays disk information, can read SMART data, and provides a visual surface-scan workflow for a selected device.

- แสดงข้อมูลดิสก์ อ่านข้อมูล SMART ได้ และมีขั้นตอนสแกนพื้นผิวดิสก์พร้อมแผนภาพสำหรับอุปกรณ์ที่เลือก

- Scans a selected device for recoverable files, with name and extension filters and a separate destination folder.

- สแกนอุปกรณ์ที่เลือกเพื่อค้นหาไฟล์ที่อาจกู้คืนได้ พร้อมตัวกรองชื่อและนามสกุลไฟล์ รวมถึงเลือกโฟลเดอร์ปลายทางแยกต่างหาก

**Important:** Recovery is not guaranteed; avoid writing to the source disk and save recovered files to a different device whenever possible.

**ข้อควรทราบ:** ไม่มีการรับประกันว่าจะกู้คืนข้อมูลได้ และควรหลีกเลี่ยงการเขียนข้อมูลลงดิสก์ต้นทาง โดยบันทึกไฟล์ที่กู้คืนไปยังอุปกรณ์อื่นเมื่อทำได้

### Languages and privacy / ภาษาและความเป็นส่วนตัว

- The interface includes **38 language options**, including English and Thai.

- ส่วนติดต่อมีตัวเลือกภาษา **38 ภาษา** รวมถึงภาษาอังกฤษและภาษาไทย

- The app does not collect the computer name or email address and does not run undisclosed telemetry, according to the project documentation.

- ตามเอกสารของโปรเจ็กต์ แอปไม่เก็บชื่อคอมพิวเตอร์หรืออีเมล และไม่มี telemetry ที่ทำงานโดยไม่แจ้งให้ผู้ใช้ทราบ

## Install / ติดตั้ง

### Option 1: Build and install a Flatpak bundle / วิธีที่ 1: สร้างและติดตั้ง Flatpak bundle

Install Flatpak, `flatpak-builder`, `curl`, and GPG on an x86_64 Linux system first.

ติดตั้ง Flatpak, `flatpak-builder`, `curl` และ GPG บนระบบ Linux x86_64 ก่อน

The first build needs an internet connection to download the GNOME Platform 51 and verified upstream sources.

การ build ครั้งแรกต้องเชื่อมต่ออินเทอร์เน็ตเพื่อดาวน์โหลด GNOME Platform 51 และซอร์สต้นทางที่ผ่านการตรวจสอบแล้ว

```bash
git clone https://github.com/Geng-26/Geng-Ultimate.git
cd Geng-Ultimate
./build-flatpak.sh
```

Install the generated bundle from the project directory.

ติดตั้ง bundle ที่สร้างเสร็จจากไดเรกทอรีของโปรเจ็กต์

```bash
flatpak install --user --bundle ./Geng-Ultimate.flatpak
```

Launch the app from your desktop application menu, or run:

เปิดแอปจากเมนูโปรแกรมบนเดสก์ท็อป หรือใช้คำสั่ง:

```bash
flatpak run io.github.gtzx26.GengUltimate
```

The build script currently creates an **x86_64** bundle and refuses to overwrite an existing bundle in the project directory.

สคริปต์ build ปัจจุบันสร้าง bundle สำหรับ **x86_64** และจะไม่เขียนทับ bundle ที่มีอยู่แล้วในไดเรกทอรีโปรเจ็กต์

### Option 2: Build the Rust application / วิธีที่ 2: build แอป Rust

A Rust toolchain and GTK 4 development libraries are required for a native Cargo build.

การ build ด้วย Cargo โดยตรงต้องมี Rust toolchain และไลบรารีสำหรับพัฒนา GTK 4

```bash
cargo build --release
```

## Usage notes / หมายเหตุการใช้งาน

Some system-level actions may request administrator approval or depend on tools provided by your Linux distribution.

การทำงานระดับระบบบางอย่างอาจขออนุมัติจากผู้ดูแลระบบ หรือขึ้นอยู่กับเครื่องมือที่ดิสทริบิวชัน Linux ของคุณจัดเตรียมไว้

Review each confirmation before approving it, especially for disk operations, and make backups before attempting data recovery.

โปรดอ่านรายละเอียดทุกครั้งก่อนกดยืนยัน โดยเฉพาะการทำงานกับดิสก์ และควรสำรองข้อมูลก่อนทดลองกู้คืนข้อมูล

## Technology / เทคโนโลยี

- **Application:** Rust, GTK 4, and the GNOME Platform 51 Flatpak runtime.
- **แอปพลิเคชัน:** Rust, GTK 4 และ Flatpak runtime ของ GNOME Platform 51
- **Media tools:** `yt-dlp` and FFmpeg.
- **เครื่องมือสื่อ:** `yt-dlp` และ FFmpeg
- **Translations:** JSON-based language resources bundled with the application.
- **คำแปล:** ทรัพยากรภาษาในรูปแบบ JSON ที่รวมอยู่ในแอป

## Project layout / โครงสร้างโปรเจ็กต์

- `src/` — Application source code.
- `src/` — ซอร์สโค้ดของแอปพลิเคชัน
- `assets/` — Application icon, translations, donation image, and third-party notices.
- `assets/` — ไอคอนแอป คำแปล รูปภาพสนับสนุน และประกาศซอฟต์แวร์จากบุคคลที่สาม
- `packaging/` — Flatpak manifest, desktop entry, app metadata, and FFmpeg build configuration.
- `packaging/` — Flatpak manifest, desktop entry, metadata ของแอป และการตั้งค่า build FFmpeg
- `build-flatpak.sh` — Verified Flatpak bundle build script.
- `build-flatpak.sh` — สคริปต์สร้าง Flatpak bundle พร้อมขั้นตอนตรวจสอบซอร์ส
- `README_TH.md` — Original Thai-language project notes.
- `README_TH.md` — เอกสารแนะนำโปรเจ็กต์ภาษาไทยฉบับเดิม

## License and third-party software / สัญญาอนุญาตและซอฟต์แวร์จากบุคคลที่สาม

The application declares **GPL-3.0-or-later**. Bundled components have their own terms; see [`assets/THIRD_PARTY_NOTICES.md`](assets/THIRD_PARTY_NOTICES.md) for details.

แอปพลิเคชันระบุสัญญาอนุญาต **GPL-3.0-or-later** ส่วนซอฟต์แวร์ที่รวมมาด้วยอาจมีเงื่อนไขของตนเอง โปรดดูรายละเอียดที่ [`assets/THIRD_PARTY_NOTICES.md`](assets/THIRD_PARTY_NOTICES.md)

## Contributing / การมีส่วนร่วม

Bug reports, ideas, and pull requests are welcome.

ยินดีรับรายงานข้อผิดพลาด ไอเดีย และ pull request

Please include your Linux distribution, steps to reproduce the issue, and any relevant error message when reporting a problem.

เมื่อรายงานปัญหา โปรดระบุดิสทริบิวชัน Linux ขั้นตอนที่ทำให้เกิดปัญหา และข้อความผิดพลาดที่เกี่ยวข้อง
