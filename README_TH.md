# Geng-Ultimate

แอป Flatpak สำหรับ Linux เขียนส่วนติดต่อและงานจัดการด้วย Rust/GTK 4 โดยไม่ใช้ Python เป็นโค้ดแอป

## ฟังก์ชัน

- ตรวจดิสโทรจาก `/etc/os-release` และเลือกคำสั่งอัปเดต/ล้างแพ็กเกจตาม APT, DNF, YUM, Pacman, Zypper, APK หรือ XBPS
- ดาวน์โหลด URL เป็น MP4, M4A หรือ FLAC ด้วย yt-dlp ที่บรรจุในแอป
- แปลงไฟล์ด้วย FFmpeg โดยแสดงความคืบหน้า ยกเลิกงานได้ และไม่เขียนทับไฟล์เดิม
- เมนูภาษา 37 ภาษา โดยยึดชุดภาษาจาก GST
- เก็บ URL หนึ่งรายการต่อหนึ่งบรรทัดที่ `~/Geng-Ultimate/URL_Link/URL.txt`
- หน้า About แสดง QR ที่ผู้ใช้แนบ พร้อมข้อมูลบัญชี Stripe และ Bitcoin ตามคำขอ

แอปไม่เก็บชื่อเครื่อง ไม่ส่งอีเมล และไม่มี telemetry ที่ทำงานโดยไม่แจ้งผู้ใช้

## สร้าง Flatpak

ต้องมี Flatpak, flatpak-builder, curl, GPG และการเชื่อมต่ออินเทอร์เน็ตครั้งแรกเพื่อดึง GNOME Platform 51 กับ source ที่ตรวจ checksum/signature แล้ว โดย Cargo/Rust ใช้จาก SDK extension ภายใน build

```bash
./build-flatpak.sh
```

ไฟล์จะถูกสร้างเป็น `Geng-Ultimate.flatpak` พร้อม SHA-256 ในโฟลเดอร์โปรเจกต์ การ build ปัจจุบันกำหนดเป้าหมาย x86_64

## ติดตั้ง

```bash
flatpak install --user --bundle ./Geng-Ultimate.flatpak
```

หน้า Linux Settings ขอการยืนยันก่อนเรียก `pkexec` สำหรับคำสั่งระบบ ต้องมี Polkit agent ที่ใช้งานได้และสิทธิ์ผู้ดูแลระบบ
