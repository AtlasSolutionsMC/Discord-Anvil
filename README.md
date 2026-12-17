# Anvil 0.2

โปรแกรมจัดการ Discord Stable, Canary Electron และ Canary Phoenix สำหรับ Windows x64

## เริ่มใช้

เปิด `anvil.exe` เพื่อเข้า Launcher เลือกเวอร์ชันจากการ์ด กด Launch เพื่อเปิดโดยตรง หรือเลือก Canary default เพื่อกำหนดตัวที่เปิดจาก launcher ของ Canary ในครั้งถัดไป ปุ่ม Refresh สแกนใหม่และรักษาตัวเลือกเดิมตราบใดที่ยังพบไฟล์เดิม

## ย้ายการตั้งค่า

1. ปิด Discord ทั้งสองตัว รวมถึงใน system tray เพื่อป้องกันการเขียนทับ
2. เปิด Import settings เลือก From และ To แล้วกด Compare
3. ตรวจค่า Current destination กับ New value แล้วเลือกเฉพาะรายการที่ต้องการ กด Import selected

รองรับเฉพาะค่าที่มีอยู่และผ่านการตรวจชนิดทั้งสองฝั่ง เครื่องหมายขีดหมายถึงไม่มีค่าหรือไม่รองรับ

- ทุกคู่รองรับตำแหน่ง ขนาดหน้าต่าง และสถานะขยายเต็มหน้าต่าง พิกัดและขนาดปัดเป็นจำนวนเต็ม
- ระหว่าง Electron สองตัวรองรับสีพื้นหลัง รูปแบบเสียง และ hardware acceleration เมื่อมีคีย์ตรงกัน
- ไม่โอนข้อมูลบัญชี คุกกี้ โทเคน หรือ Chromium LevelDB และไม่แก้ไบนารี Discord

เมื่อเขียนทับไฟล์เดิมจะสำรองไฟล์เต็มเป็น `ชื่อเดิม.เวลา-process.bak` ในโฟลเดอร์เดียวกัน หากต้องการคืนค่าให้ปิด Discord และคัดลอกไฟล์สำรองกลับเป็นชื่อเดิม **เก็บไฟล์สำรองไว้เป็นส่วนตัว** เพราะไฟล์เดิมอาจมีข้อมูลบัญชีอยู่ด้วย การนำเข้าจะจัดรูปแบบ JSON ใหม่

## CLI

```powershell
.\anvil.exe scan
.\anvil.exe status
.\anvil.exe switch phoenix
.\anvil.exe switch electron
.\anvil.exe run --client stable
.\anvil.exe prefs-diff --from stable --to phoenix
.\anvil.exe prefs-import --from stable --to phoenix --key width,height
```

คำสั่งสุดท้ายแสดงตัวอย่างเท่านั้น เมื่อตรวจแล้วเพิ่ม `--apply` เพื่อเขียนจริง คำสั่ง prefs-diff มีค่าเริ่มต้นเป็น phoenix ไป electron

## Build

ติดตั้ง Rust stable สำหรับ Windows GNU แล้วใช้สคริปต์ที่เรียก linker จาก toolchain โดยตรง

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
.\build.cmd
.\build.cmd test --locked
.\build.cmd clippy --all-targets --locked -- -D warnings
.\build.cmd build --release --locked
```

ไฟล์ผลลัพธ์อยู่ใน `target\x86_64-pc-windows-gnu\debug` หรือ `release` หากมี MinGW-w64 แบบเต็มใน PATH อยู่แล้ว สามารถใช้ `cargo +stable-x86_64-pc-windows-gnu build --locked` ได้โดยตรง

[โครงสร้างและข้อจำกัด](docs/ARCHITECTURE.md)