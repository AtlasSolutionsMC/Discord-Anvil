# Phoenix Access Gate Bypass — Full Method ( reproduce จากเครื่องเปล่า )

> เป้าหมาย: ทำให้ Discord Canary **Phoenix** (Rust client) ใช้งานได้บน
> account ที่ไม่ได้อยู่ใน rollout bucket — โดยไม่แก้ binary ของ Discord
>
> ผลลัพธ์ที่ต้องได้: หน้าต่าง Phoenix แสดง Discord UI ปกติ แทนหน้า
> "This client is only available for select users" (No Access)
>
> ทดสอบบน: Windows 11 x64, `phoenix-2.0.101917`, channel `canary`,
> account id `865076387202859019` — 2026-12-17

---

## สารบัญ

1. [ภาพรวมกลไก](#1-ภาพรวมกลไก)
2. [สิ่งที่ต้องเตรียม](#2-สิ่งที่ต้องเตรียม)
3. [ขั้นที่ 1 — ติดตั้ง mitmproxy + CA cert](#3-ขั้นที่-1--ติดตั้ง-mitmproxy--ca-cert)
4. [ขั้นที่ 2 — ตั้ง system proxy](#4-ขั้นที่-2--ตั้ง-system-proxy)
5. [ขั้นที่ 3 — ติดตั้ง addon `mitm_phoenix.py`](#5-ขั้นที่-3--ติดตั้ง-addon-mitm_phoenixpy)
6. [ขั้นที่ 4 — หา experiment IDs จาก binary](#6-ขั้นที่-4--หา-experiment-ids-จาก-binary)
7. [ขั้นที่ 5 — รันและ verify](#7-ขั้นที่-5--รันและ-verify)
8. [ขั้นที่ 6 — ทำให้ auto-start (integration กับ anvil)](#8-ขั้นที่-6--ทำให้-auto-start)
9. [Troubleshooting](#9-troubleshooting)
10. [ข้อจำกัดที่ต้องรู้](#10-ข้อจำกัดที่ต้องรู้)

---

## 1. ภาพรวมกลไก

```
Discord server ──WSS (TLS)──> mitmproxy ──> Phoenix client
                    ▲
        addon แก้เฉพาะ READY payload:
        1. ถอด zstd-stream (decompressobj ต่อ connection)
        2. parse JSON → apex_experiments.assignments
        3. flip ทุก variant → 1 + inject phoenix IDs
        4. recompress → ส่งต่อให้ client
```

**ทำไมได้ผล:** gate ไม่ได้ถาม server ว่า "ให้ใช้ไหม" — server แค่ส่ง
experiment assignments มา แล้ว **client ตัดสินเอง** ว่าจะ render app หรือ
render "No Access" (ใน `access_gate.rs`) ดังนั้นถ้าเราแก้ข้อมูลที่ client
ได้รับให้ดูเหมือนอยู่ bucket treatment → client จะ render app ปกติ

**สิ่งที่ต้อง bypass มี 3 ชั้น และเราผ่านครบแล้ว:**

| ชั้น | สิ่งที่เจอ | สถานะ |
|---|---|---|
| Network | Phoenix ใช้ system proxy (WinHTTP) → MITM ได้ | ✅ |
| Encoding | gateway ใช้ `zstd-stream` ต่อเนื่อง ต้องถอด+บีบอัดใหม่ | ✅ |
| Mapping | ไม่รู้ว่า experiment ID ตัวไหนคือ phoenix-app-access | ✅ แกะจาก binary |

---

## 2. สิ่งที่ต้องเตรียม

- Windows 10/11 x64
- Discord Canary ที่มี Phoenix ติดตั้งแล้ว
  (`%LOCALAPPDATA%\DiscordCanary\phoenix-<version>\DiscordCanary.exe`)
- Login Discord Canary (Electron) ไว้ก่อน — Phoenix sync session จาก
  Electron ผ่าน `electron_sync`
- Python 3.10+ (สำหรับ mitmproxy + addon)
- `anvil` build แล้ว (สำหรับรัน `anvil run --client phoenix` — หรือจะ
  รัน exe Phoenix ตรง ๆ ก็ได้)

เช็ค path สำคัญ:

```
Phoenix exe : %LOCALAPPDATA%\DiscordCanary\phoenix-<version>\DiscordCanary.exe
Phoenix data: %LOCALAPPDATA%\DiscordCanary-PhoenixData\
  ├── device_prefs.json     ← experiments cache / client_switch
  ├── cache.sqlite          ← store (guilds/channels/messages)
  └── logs\discord-desktop.log  ← ดู "access gate shown blocked"
Electron data: %APPDATA%\discordcanary\  (settings.json, LevelDB)
```

---

## 3. ขั้นที่ 1 — ติดตั้ง mitmproxy + CA cert

```bash
pip install mitmproxy zstandard
```

**CA cert (สำคัญ — ทำครั้งเดียว):**

1. รัน `mitmdump` สั้น ๆ ครั้งหนึ่งเพื่อให้มัน generate cert:
   ```bash
   mitmdump --listen-port 8080   # กด Ctrl+C ออกหลังเห็น "Proxy server listening"
   ```
2. cert จะอยู่ที่ `~/.mitmproxy/mitmproxy-ca-cert.cer`
3. **Import เข้า Windows Root store** (double-click → Install Certificate
   → Local Machine → Place all certificates → Trusted Root
   Certification Authorities) — ถ้าไม่ import TLS จะ verify fail

ทดสอบ:

```bash
mitmdump --listen-host 127.0.0.1 --listen-port 8080 &
curl -x http://127.0.0.1:8080 -o NUL -w "%{http_code}" https://example.com
# ต้องได้ 200 — ถ้าได้ 000 = cert ยังไม่ trusted หรือ proxy ไม่ขึ้น
```

---

## 4. ขั้นที่ 2 — ตั้ง system proxy

Phoenix ใช้ WinHTTP → respect **system proxy** (ไม่ใช่ env var):

- Windows Settings → Network & Internet → Proxy → Manual proxy setup
  → `127.0.0.1:8080` → Save
- หรือ registry: `HKCU\Software\Microsoft\Windows\CurrentVersion\
  Internet Settings` → `ProxyEnable=1`, `ProxyServer=127.0.0.1:8080`

> หมายเหตุ: ระบบนี้ proxy ทั้งเครื่อง — traffic อื่นจะผ่าน mitmproxy ด้วย
> (ไม่เป็นไร แค่ช้าลงนิดหน่อย) ถ้าอยากจำกัดเฉพาะ Discord ภายหลังทำได้
> แต่ system proxy คือวิธีที่ง่ายและพิสูจน์แล้วว่าใช้ได้

---

## 5. ขั้นที่ 3 — ติดตั้ง addon `mitm_phoenix.py`

ไฟล์อยู่ที่ `tools/mitm_phoenix.py` ใน repo นี้ — copy ไปใช้ได้เลย
โครงสร้าง 3 ส่วน:

### 5.1 zstd-stream streaming state

```python
_STREAMS = {}        # (id(flow), direction) -> {"idx","obj"} decompressobj
_COMPRESSORS = {}    # id(flow) -> compressobj (เฉพาะ to_client)
REWRITE = os.environ.get("PHX_REWRITE", "0") == "1"
```

- gateway ใช้ **zstd stream ต่อเนื่องข้ามหลาย WS message** — ห้ามใช้
  `ZstdDecompressor().decompress()` ทีละก้อน ต้อง `decompressobj()`
  feed ทีละ message ตามลำดับ
- format ที่ Discord ใช้: ลอง `FORMAT_ZSTD1_MAGICLESS` ก่อน แล้วค่อย
  `FORMAT_ZSTD1` (โค้ดเดิมลอง 2 format เผื่อ)

### 5.2 Experiment IDs (ดูขั้นที่ 4)

```python
PHOENIX_IDS = [3746822912, 865574362, 437195989, 1687437585]
```

### 5.3 `_flip_variants` — หัวใจของ rewrite

```python
def _flip_variants(node, stats):
    if isinstance(node, dict):
        for k, v in node.items():
            if k == "assignments" and isinstance(v, list):
                present = set()
                for entry in v:
                    if isinstance(entry, list) and entry and isinstance(entry[0], int):
                        present.add(entry[0])
                        if len(entry) >= 2 and isinstance(entry[1], int) and entry[1] != 1:
                            entry[1] = 1
                            stats[0] += 1
                for pid in PHOENIX_IDS:
                    if pid not in present:
                        v.append([pid, 1, 0, 1])   # inject [id, variant=1, flags=0, rev=1]
                        stats[0] += 1
                        present.add(pid)
            else:
                _flip_variants(v, stats)
    elif isinstance(node, list):
        for v in node:
            _flip_variants(v, stats)
```

ทำ 2 อย่าง:
1. **flip** variant ของ experiment ที่มีอยู่ทุกตัว → 1
   (ระวัง: อาจเปิด feature อื่นที่ไม่ตั้งใจ — ถ้าไม่อยาก flip ให้ลบ
   block `entry[1] = 1` ออก เหลือแค่ inject)
2. **inject** phoenix IDs 4 ตัวเข้าไปในทุก `assignments` list —
   เพราะ server **ไม่ส่ง ID พวกนี้มาเลย** (นี่คือเหตุผลที่ gate
   ฟ้อง `reason="unassigned"` — ไม่มี assignment ให้ lookup)

### 5.4 `_maybe_rewrite` — หา apex subtree แล้วแก้

- ค้น `apex_experiments` key แบบ recursive (มันอยู่ที่
  `d.apex_experiments` ใน READY แต่เขียน recursive เผื่อย้ายที่)
- serialize กลับด้วย `json.dumps(doc, separators=(",",":"))`
  (compact — ขนาดใกล้เคียงของเดิม)

### 5.5 recompress — สำคัญมาก ห้ามพลาด

```python
def _recompress(flow, doc: bytes):
    cobj = _compressor_for(flow)
    comp = cobj.compress(doc)
    comp += cobj.flush(zstd.COMPRESSOBJ_FLUSH_BLOCK)
    return comp
```

**กฎเหล็ก:** ทุก binary WS frame `to_client` ต้องผ่าน
`decompress → (maybe modify) → recompress` **ทั้งหมด** — แม้ตัวที่ไม่
แก้ ถ้าส่ง compressed bytes เดิมของ Discord ปนกับ bytes จาก
compressor ของเรา zstd stream จะพัง client disconnect ทันที

ใน `websocket_message` hook:

```python
if (REWRITE and direction == "to_client"
        and not raw.startswith(b"{") and not raw.startswith(b"[")
        and len(raw) > 2):
    doc, flipped = _maybe_rewrite(flow, dec)
    comp = _recompress(flow, doc)
    if comp is not None:
        msg.content = comp   # mitmproxy ส่งต่อ content ที่แก้แล้ว
```

- frame ที่ขึ้นต้นด้วย `{`/`[` = JSON plaintext (HELLO, heartbeat,
  IDENTIFY) → ไม่แตะ
- log field `flipped` ใน `ws.jsonl` ใช้เช็คว่า rewrite ทำงาน
  (READY ควรได้ ~100+)

รัน:

```bash
PHX_REWRITE=1 mitmdump --listen-host 127.0.0.1 --listen-port 8080 \
    -s mitm_phoenix.py
```

---

## 6. ขั้นที่ 4 — หา experiment IDs จาก binary

นี่คือขั้นที่ยากที่สุด — ต้อง reverse engineer `DiscordCanary.exe`
(~565MB, stripped, Rust) เพื่อหา mapping `experiment name → apex ID`

### 6.1 ทำไมต้องหา

- Gate เช็ค experiment `phoenix-app-access` ผ่าน **numeric apex ID**
  ไม่ใช่ชื่อ — ID เป็น u32
- ชื่ออยู่ใน binary แต่ ID ไม่ได้อยู่ติดกัน — ต้องหา struct ที่ map กัน
- Server ไม่ส่ง ID ของ experiment ที่ unassigned มา → ถ้าไม่รู้ ID
  ก็ inject ไม่ได้ (ลอง hash name ทุกแบบไม่ match — ID เป็น server-
  assigned ไม่ใช่ hash)

### 6.2 Algorithm (ทำซ้ำได้ทุก build)

**Step A — parse PE sections** หา `.rdata` (names อยู่ในนี้):

```
PE header: offset ที่ 0x3c → "PE\0\0"
sections: pe_offset + 24 + size_of_optional_header
แต่ละ section 40 bytes: name[8], virtual_size, virtual_address,
                        raw_size, raw_ptr
```

สำหรับ build 101917:

```
.text   va=0x1000      raw=0x400        size~0x13ecd400
.rdata  va=0x13ecf000 raw=0x13ecd800   size~0xc33ac00
.data   va=0x2020a000 raw=0x20208400
imagebase = 0x140000000
```

mapping: `VA = 0x140000000 + (file_offset - raw_ptr) + virtual_address`
(เฉพาะ offset ที่อยู่ใน .rdata range `0x13ecd800 .. 0x20208400`)

**Step B — หา offset ของชื่อ experiment**

```python
import re
data = open(PHOENIX_EXE, 'rb').read()
names = [b'2026-12-phoenix-app-access-desktop',
         b'2026-12-phoenix-rollout-desktop',
         b'2026-11-phoenix-app-access',
         b'2026-11-phoenix-rollout']
for n in names:
    print(n, [hex(m.start()) for m in re.finditer(re.escape(n), data)])
```

แต่ละชื่อจะเจอ ~2 offsets — อันที่อยู่ใน .rdata คือ string constant
(อีกอันเป็น string data ของตารางอื่น)

**Step C — ค้น pointer กลับ (x-ref)**

Rust `&str` = fat pointer `(ptr: *const u8, len: usize)` — ตาราง
experiment จะเก็บ VA ของ string + ความยาวแยกกัน

```python
import struct
va = IMAGE_BASE + rva_of_name   # ดู 6.2A
pat = struct.pack('<Q', va)
hits = [m.start() for m in re.finditer(re.escape(pat), data)]
# hits = file offsets ของ qword ที่ชี้ไปชื่อ → อยู่ใน struct table
```

**Step D — อ่าน struct รอบ ๆ hit**

Dump qwords รอบ hit จะเจอ 2 รูปแบบ table:

- **Table 1** (stride 0x28): `{name_ptr, name_len, group_ptr,
  group_len, kind, pad}` — **ไม่มี ID** (เป็น registry สำหรับ UI/
  naming) — ข้ามไป
- **Table 2** (stride 0x30): `{name_ptr, name_len, group_ptr,
  group_len, id:u64, pad}` — **id อยู่ที่ +0x20** เป็นค่า u32-range
  ← อันนี้คือตัวจริง

ยืนยันว่าใช่ table 2 โดย: ค่า id ต้องอยู่ในช่วงเดียวกับ assignment IDs
ที่เห็นใน READY (~`0 .. 4.3e9`, เช่น `4240376458`, `1039409519`)
และ `name_len` ต้องตรงความยาว string จริง

**Step E — script พร้อมใช้**

```python
import struct, re, sys

EXE = r'C:\Users\<user>\AppData\Local\DiscordCanary\phoenix-<ver>\DiscordCanary.exe'
IMG = 0x140000000
# section .rdata ของ build 101917 — build ใหม่ต้อง parse PE ใหม่
RDATA_RAW, RDATA_VA, RDATA_END = 0x13ecd800, 0x13ecf000, 0x20208400

data = open(EXE, 'rb').read()

def off2va(o):
    if RDATA_RAW <= o < RDATA_END:
        return IMG + (o - RDATA_RAW) + RDATA_VA
    return None

targets = [b'2026-12-phoenix-app-access-desktop',
           b'2026-12-phoenix-rollout-desktop',
           b'2026-11-phoenix-app-access',
           b'2026-11-phoenix-rollout']

for name in targets:
    for m in re.finditer(re.escape(name), data):
        o = m.start()
        va = off2va(o)
        if va is None:
            continue
        # find qword refs to this string VA
        pat = struct.pack('<Q', va)
        for h in re.finditer(re.escape(pat), data):
            ho = h.start()
            # candidate id at +0x20 from the name_ptr field
            idoff = ho + 0x20
            if idoff + 8 <= len(data):
                q = struct.unpack('<Q', data[idoff:idoff+8])[0]
                namelen = struct.unpack('<Q', data[ho+8:ho+16])[0]
                if namelen == len(name) and q < 2**32 and q > 0:
                    print(f'{name.decode():45s} file={hex(o)} ref={hex(ho)} ID={q} ({hex(q)})')
```

> หมายเหตุ: table 2 ไม่ได้อยู่ติดกันเป็น array — entries กระจาย
> (hashbrown-style) ดังนั้นต้องค้นจาก pointer ref ทีละชื่อ ไม่ใช่ scan
> array ตรง ๆ

**ผลลัพธ์ build 101917:**

| experiment | ID (decimal) | ID (hex) |
|---|---|---|
| 2026-12-phoenix-app-access-desktop | 3746822912 | 0xdf53fb00 |
| 2026-12-phoenix-rollout-desktop | 865574362 | 0x33979dda |
| 2026-11-phoenix-app-access | 437195989 | 0x1a0f14d5 |
| 2026-11-phoenix-rollout | 1687437585 | 0x64944111 |

ถ้า build ใหม่ IDs เปลี่ยน → รัน script ซ้ำ ใส่ section offsets ใหม่
(parse PE header อัตโนมัติได้ — ดู 6.2A)

---

## 7. ขั้นที่ 5 — รันและ verify

```bash
# terminal 1: proxy
cd <repo>/tools
PHX_REWRITE=1 mitmdump --listen-host 127.0.0.1 --listen-port 8080 -s mitm_phoenix.py

# terminal 2: run phoenix
cd <repo>
anvil switch phoenix          # ครั้งแรก/เมื่อต้องการ
anvil run --client phoenix
```

**Verify 3 จุด:**

1. `tools/ws.jsonl` — หา record ล่าสุดที่มี `"READY"`:
   ```json
   {"t":"ws","dir":"to_client","flipped":107,"rw":"ok",...}
   ```
   `flipped` ต้อง > 0 (ครั้งแรกที่เห็น ~107 = 99 flips + 8 injects)
2. `%LOCALAPPDATA%\DiscordCanary-PhoenixData\logs\discord-desktop.log`
   — **ต้องไม่มี** `"access gate shown blocked"` หลัง boot
   (ถ้ามี = rewrite ไม่ทำงาน ดู troubleshooting)
3. หน้าจอ — เห็น Discord UI (server list, channels) แทน No Access

**สัญญาณว่า rewrite ทำงานถูกต้อง:**
- `ws.jsonl` มี `"rw":"ok"` ทุก binary to_client frame
- ไม่มี error ใน `mitm_rewrite.log`
- gateway ไม่ reconnect ถี่ (stream ไม่พัง)

---

## 8. ขั้นที่ 6 — Auto-start (ใช้งานจริงแล้ว)

`anvil run --client phoenix` (CLI) และปุ่ม Launch ใน GUI **จัดการทุกอย่าง
อัตโนมัติแล้ว** ผ่าน `src/proxy.rs`:

1. ก่อน launch:
   - เช็ค `127.0.0.1:8080` ว่ามี listener อยู่แล้วไหม (reuse ถ้ามี)
   - ถ้าไม่มี → หา `mitmdump` (env `ANVIL_MITMDUMP` → `where mitmdump`
     → `%APPDATA%\Python\Python3xx\Scripts\mitmdump.exe`) แล้ว spawn
     พร้อม `-s tools/mitm_phoenix.py` และ env `PHX_REWRITE=1`
     (หา script โดยเดินขึ้นจาก exe path หา `tools/mitm_phoenix.py`
     หรือระบุ `ANVIL_MITM_SCRIPT`)
   - อ่าน `HKCU\...\Internet Settings` (ProxyEnable/ProxyServer/
     ProxyOverride) เก็บไว้ → set `ProxyEnable=1`,
     `ProxyServer=127.0.0.1:8080`
2. ระหว่างรัน: `ProxyGuard` ถูกเก็บไว้ใน `children` ของ GUI /
   ใน `run_gated` ของ CLI
3. หลัง Discord exit: guard drop → restore proxy เดิม
   (mitmdump ที่ anvil spawn ไว้จะยังรันต่อ — ครั้งหน้าจะ reuse)

ข้อควรระวัง:
- system proxy กระทบทั้งเครื่องระหว่างที่ Phoenix เปิดอยู่ — restore
  อัตโนมัติตอน Phoenix ปิด
- ถ้า anvil spawn mitmdump เองแล้วค้างอยู่ → ปิดเองด้วย
  `taskkill /IM mitmdump.exe` หรือปล่อยไว้ (เปลือง RAM นิดหน่อย)
- ทางเลือกในอนาคต: เขียน rewriter เป็น Rust ใน anvil เลย (local
  proxy ของตัวเอง ไม่ต้องพึ่ง Python) — ดู TODO ด้านล่าง

---

## 9. Troubleshooting

| อาการ | สาเหตุที่เป็นไปได้ | แก้ |
|---|---|---|
| `ws.jsonl` ไม่มี `"rw":"ok"` | `PHX_REWRITE` ไม่ได้ set / zstd ไม่มี | export env, `pip install zstandard` |
| Phoenix disconnect ตอน gateway | recompress ผิด — ส่ง bytes เดิมปน | ต้อง recompress **ทุก** binary frame |
| `flipped=0` บน READY | script เก่า (ก่อน inject) / READY ไม่มี apex | restart mitmdump หลังแก้ script |
| ยัง No Access + `reason=unassigned` | IDs ผิด (build เปลี่ยน) หรือ inject ไม่ถึง | re-extract IDs (ขั้น 6), เช็ค READY ใน ws.jsonl ว่ามี ID ไหม |
| ยัง No Access + reason อื่น | experiment ID ถูกแต่ variant ผิด / gate เช็ค field อื่น | ลอง variant=2,3 หรือดู log reason ใหม่ |
| TLS error / connection fail | CA cert ยังไม่ trusted | import `mitmproxy-ca-cert.cer` เข้า Root store |
| Browser/แอปอื่นช้า | system proxy ส่งทุกอย่างผ่าน mitm | ปกติ; ปิด proxy เมื่อไม่ใช้ |

**ถ้า gate ยังเด้งหลัง inject ครบ:** เป็นไปได้ว่า gate เช็ค
`desktop.client_switch.install_rollout` (คนละ field กับ apex) —
field นี้อยู่ใน `device_prefs.json` แต่ server เขียนทับ; ถ้าเป็น
เคสนี้ต้องหา endpoint ที่ set มัน (ยังไม่เจอใน traffic ที่ log ไว้)

---

## 10. ข้อจำกัดที่ต้องรู้

- **Nitro ไม่ได้ปลด** — server เช็คสิทธิ์ทุก request; client ไหนก็
  เหมือนกัน
- **ID อาจเปลี่ยนทุก build** — Discord อัปเดต binary ~ทุกสัปดาห์;
  ถ้า experiment table เปลี่ยนต้อง re-extract (ขั้น 6)
- **variant flip มีผลข้างเคียง** — บังคับทุก experiment = treatment
  อาจเปิด feature ที่ไม่ตั้งใจ; แคบลงได้โดย inject อย่างเดียว
- **"access gate: grants unreadable, push access fails closed"** —
  บาง push/grant อาจ fail เงียบ ๆ
- **ต้องมี proxy ตลอด** — ถ้า mitmdump ตาย = Phoenix หลุด/ใช้งานไม่ได้
  (ขึ้นกับว่า client retry ยังไง)
- **วิธีนี้ไม่ใช่ "official"** — Discord อาจเปลี่ยน protocol/encoding
  เมื่อไหร่ก็พังได้; เก็บ `tools/mitm_phoenix.py` ไว้ debug

---

## ไฟล์ที่เกี่ยวข้อง

```
tools/mitm_phoenix.py      ← addon (logging + rewrite)
tools/ws.jsonl             ← websocket frame log (READY, flipped)
tools/flows.jsonl          ← HTTP request/response log
tools/resps/               ← dumped API response bodies
src/proxy.rs               ← anvil: auto-start mitmdump + system proxy guard
src/launch.rs              ← spawn_gated / run_gated
docs/PHOENIX_GATE_BYPASS.md ← doc นี้
```

## TODO ที่เหลือ

- [x] `anvil run --client phoenix` auto-start mitmdump + set/restore
      system proxy (CLI + GUI)
- [ ] port rewriter เป็น Rust ใน anvil เลย (เลิกพึ่ง Python/mitmproxy)
- [ ] detect build ใหม่ → re-extract IDs จาก binary อัตโนมัติ
- [ ] ทางเลือกที่เบากว่า: binary patch `access_gate` (ต้อง RE binary
      565MB — ยากกว่า แต่ไม่ต้องมี proxy)
