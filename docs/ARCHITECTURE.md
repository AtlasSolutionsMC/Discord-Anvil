# Anvil 0.2 — Windows x64

| Client | ตำแหน่งโปรแกรมใน %LOCALAPPDATA% | ไฟล์ตั้งค่า |
| --- | --- | --- |
| Stable | Discord/app-<version>/Discord.exe | %APPDATA%/discord/settings.json |
| Canary Electron | DiscordCanary/app-<version>/DiscordCanary.exe | %APPDATA%/discordcanary/settings.json |
| Canary Phoenix | DiscordCanary/phoenix-<version>/DiscordCanary.exe | %LOCALAPPDATA%/DiscordCanary-PhoenixData/device_prefs.json |

- discovery สแกนไฟล์จริง เรียงเลขเวอร์ชันทีละส่วนจากมากไปน้อย ข้ามชื่อโฟลเดอร์ที่มี suffix และรายงานโฟลเดอร์ที่เข้าถึงไม่ได้
- state ใช้ toml_edit อ่านและเขียน distribution ระดับบนสุดใน DiscordCanary/launcher_settings.toml ค่าที่อนุญาตคือ phoenix และ electron ถ้าไม่มีไฟล์หรือคีย์จะถือว่าเป็น electron หากรูปแบบไม่ถูกต้องจะแจ้งข้อผิดพลาด
- launch เปิด exe โดยตรง CLI รอ exit code ส่วน GUI ตรวจสถานะ child process เป็นระยะ การส่งต่อไปยังโปรเซส Discord ที่เปิดอยู่แล้วอาจทำให้โปรเซสแรกจบเร็ว
- patch แปลง WINDOW_BOUNDS และ IS_MAXIMIZED ของ Electron ให้ตรงกับ desktop.window_state ของ Phoenix ซึ่งอาจเป็น JSON ซ้อนใน string โดยรักษาฟิลด์อื่นใน object เดิม คีย์เฉพาะ Electron ที่รองรับคือ BACKGROUND_COLOR, audioSubsystem และ enableHardwareAcceleration
- storage เขียนไฟล์ชั่วคราวในโฟลเดอร์เดียวกัน ตรวจข้อมูลเทียบกับตอนเปิด สำรองข้อมูลก่อนแทนที่ไฟล์เดิม และใช้ hard link หากยังไม่มีไฟล์ เหมาะกับ NTFS การตรวจไม่ใช่การล็อก Discord จึงควรปิดโปรแกรมขณะบันทึก
- gui ใช้ eframe/egui ส่วน CLI ใช้ clap ทั้งสองเรียก library เดียวกัน
- tools/dlltool.rs เป็นตัวช่วยสำหรับ build.cmd บน Windows x64 ใช้ rust-lld สร้าง import library จาก .def จึงไม่ต้องกำหนดพาธ gcc ของผู้ใช้รายใดรายหนึ่งในโปรเจกต์

ตำแหน่งและรูปแบบข้อมูลเป็นรายละเอียดภายใน Discord ซึ่งอาจเปลี่ยนได้ในแต่ละรุ่น การเปรียบเทียบใช้เฉพาะ JSON ที่รู้จัก ไม่อ่านบัญชีจากฐานข้อมูลของ Chromium และไม่เปิดใช้การตั้งค่าที่ไม่มีในปลายทาง
