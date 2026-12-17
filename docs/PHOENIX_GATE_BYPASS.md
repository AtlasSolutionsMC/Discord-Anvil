# Phoenix Access Gate Bypass — Full Method (reproduced on a clean machine)

> Goal: make Discord Canary **Phoenix** (Rust client) usable on an
> account that is not in the rollout bucket — without patching the
> Discord binary
>
> Expected result: the Phoenix window shows the normal Discord UI
> instead of the "This client is only available for select users"
> (No Access) page
>
> Tested on: Windows 11 x64, `phoenix-2.0.101917`, channel `canary`,
> account id `865076387202859019` — 2026-12-17

---

## Table of Contents

1. [How the mechanism works](#1-how-the-mechanism-works)
2. [Prerequisites](#2-prerequisites)
3. [Step 1 — Install mitmproxy + CA cert](#3-step-1--install-mitmproxy--ca-cert)
4. [Step 2 — Set the system proxy](#4-step-2--set-the-system-proxy)
5. [Step 3 — Install the `mitm_phoenix.py` addon](#5-step-3--install-the-mitm_phoenixpy-addon)
6. [Step 4 — Extract experiment IDs from the binary](#6-step-4--extract-experiment-ids-from-the-binary)
7. [Step 5 — Run and verify](#7-step-5--run-and-verify)
8. [Step 6 — Auto-start (anvil integration)](#8-step-6--auto-start-anvil-integration)
9. [Troubleshooting](#9-troubleshooting)
10. [Known limitations](#10-known-limitations)

---

## 1. How the Mechanism Works

```
Discord server ──WSS (TLS)──> mitmproxy ──> Phoenix client
                    ▲
        addon rewrites only the READY payload:
        1. Strip zstd-stream (per-connection decompressobj)
        2. Parse JSON → apex_experiments.assignments
        3. Flip every variant → 1 + inject phoenix IDs
        4. Recompress → forward to client
```

**Why it works:** the gate does not ask the server "may I use it?" —
the server only sends experiment assignments, and the **client decides
themselves** whether to render the app or render "No Access" (in
`access_gate.rs`). So if we rewrite the data the client receives to
look like it is in the treatment bucket → the client renders the app
normally.

**There are 3 layers to bypass, and all are handled:**

| Layer | What was found | Status |
|---|---|---|
| Network | Phoenix uses the system proxy (WinHTTP) → MITM works | ✅ |
| Encoding | Gateway uses continuous `zstd-stream`; must decompress + recompress | ✅ |
| Mapping | Unknown which experiment ID is phoenix-app-access | ✅ Extracted from binary |

---

## 2. Prerequisites

- Windows 10/11 x64
- Discord Canary with Phoenix installed
  (`%LOCALAPPDATA%\DiscordCanary\phoenix-<version>\DiscordCanary.exe`)
- Log in to Discord Canary (Electron) first — Phoenix syncs the session
  from Electron via `electron_sync`
- Python 3.10+ (for mitmproxy + the addon)
- `anvil` built (to run `anvil run --client phoenix` — or you can run
  the Phoenix exe directly)

Key paths to check:

```
Phoenix exe : %LOCALAPPDATA%\DiscordCanary\phoenix-<version>\DiscordCanary.exe
Phoenix data: %LOCALAPPDATA%\DiscordCanary-PhoenixData\
  ├── device_prefs.json     ← experiments cache / client_switch
  ├── cache.sqlite          ← store (guilds/channels/messages)
  └── logs\discord-desktop.log  ← look for "access gate shown blocked"
Electron data: %APPDATA%\discordcanary\  (settings.json, LevelDB)
```

---

## 3. Step 1 — Install mitmproxy + CA cert

```bash
pip install mitmproxy zstandard
```

**CA cert (important — do this once):**

1. Run `mitmdump` briefly once so it generates the cert:
   ```bash
   mitmdump --listen-port 8080   # press Ctrl+C after seeing "Proxy server listening"
   ```
2. The cert will be at `~/.mitmproxy/mitmproxy-ca-cert.cer`
3. **Import it into the Windows Root store** (double-click → Install
   Certificate → Local Machine → Place all certificates → Trusted
   Root Certification Authorities) — if you don't import it, TLS
   verification will fail

Test:

```bash
mitmdump --listen-host 127.0.0.1 --listen-port 8080 &
curl -x http://127.0.0.1:8080 -o NUL -w "%{http_code}" https://example.com
# must return 200 — 000 means the cert is not trusted or the proxy is not up
```

---

## 4. Step 2 — Set the System Proxy

Phoenix uses WinHTTP → respects the **system proxy** (not env vars):

- Windows Settings → Network & Internet → Proxy → Manual proxy setup
  → `127.0.0.1:8080` → Save
- Or via registry: `HKCU\Software\Microsoft\Windows\CurrentVersion\
  Internet Settings` → `ProxyEnable=1`, `ProxyServer=127.0.0.1:8080`

> Note: this proxies the whole machine — other traffic also goes through
> mitmproxy (fine, just slightly slower). If you later want to limit it
> to Discord only that is possible, but the system proxy is the easy
> method that has been proven to work

---

## 5. Step 3 — Install the `mitm_phoenix.py` addon

The file is at `tools/mitm_phoenix.py` in this repo — copy it and use
it directly. It has 3 parts:

### 5.1 zstd-stream streaming state

```python
_STREAMS = {}        # (id(flow), direction) -> {"idx","obj"} decompressobj
_COMPRESSORS = {}    # id(flow) -> compressobj (to_client only)
REWRITE = os.environ.get("PHX_REWRITE", "0") == "1"
```

- The gateway uses a **continuous zstd stream across multiple WS
  messages** — never use `ZstdDecompressor().decompress()` chunk by
  chunk; you must use `decompressobj()` and feed messages one at a
  time in order
- Format used by Discord: try `FORMAT_ZSTD1_MAGICLESS` first, then
  `FORMAT_ZSTD1` (the original code tries both as a fallback)

### 5.2 Experiment IDs (see step 4)

```python
PHOENIX_IDS = [3746822912, 865574362, 437195989, 1687437585]
```

### 5.3 `_flip_variants` — the heart of the rewrite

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

It does 2 things:
1. **Flips** the variant of every existing experiment → 1
   (caution: this may enable other features unintentionally — if you
   don't want flipping, remove the `entry[1] = 1` block and keep only
   the inject)
2. **Injects** the 4 phoenix IDs into every `assignments` list —
   because the server **never sends these IDs at all** (this is why
   the gate reports `reason="unassigned"` — there is no assignment to
   look up)

### 5.4 `_maybe_rewrite` — find the apex subtree and modify it

- Recursively searches for the `apex_experiments` key (it lives at
  `d.apex_experiments` in READY, but written recursively in case it
  moves)
- Serializes back with `json.dumps(doc, separators=(",",":"))`
  (compact — size close to the original)

### 5.5 Recompress — critical, do not skip

```python
def _recompress(flow, doc: bytes):
    cobj = _compressor_for(flow)
    comp = cobj.compress(doc)
    comp += cobj.flush(zstd.COMPRESSOBJ_FLUSH_BLOCK)
    return comp
```

**Golden rule:** every binary WS frame `to_client` must go through
`decompress → (maybe modify) → recompress` **entirely** — even frames
that are not modified. If you mix Discord's original compressed bytes
with bytes from our compressor, the zstd stream breaks and the client
disconnects immediately.

In the `websocket_message` hook:

```python
if (REWRITE and direction == "to_client"
        and not raw.startswith(b"{") and not raw.startswith(b"[")
        and len(raw) > 2):
    doc, flipped = _maybe_rewrite(flow, dec)
    comp = _recompress(flow, doc)
    if comp is not None:
        msg.content = comp   # mitmproxy forwards the modified content
```

- Frames starting with `{`/`[` are plaintext JSON (HELLO, heartbeat,
  IDENTIFY) → leave untouched
- The `flipped` field in the `ws.jsonl` log verifies the rewrite is
  working (READY should be ~100+)

Run:

```bash
PHX_REWRITE=1 mitmdump --listen-host 127.0.0.1 --listen-port 8080 \
    -s mitm_phoenix.py
```

---

## 6. Step 4 — Extract Experiment IDs from the Binary

This is the hardest step — you must reverse engineer
`DiscordCanary.exe` (~565MB, stripped, Rust) to find the
`experiment name → apex ID` mapping.

### 6.1 Why it's needed

- The gate checks the `phoenix-app-access` experiment via a **numeric
  apex ID**, not the name — the ID is a u32
- The name is in the binary but the ID is not stored next to it — you
  must find the struct that maps them
- The server does not send IDs of unassigned experiments → if you
  don't know the ID you can't inject it (hashing the name in every
  way doesn't match — the ID is server-assigned, not a hash)

### 6.2 Algorithm (reproducible on every build)

**Step A — parse PE sections** to find `.rdata` (names live here):

```
PE header: offset at 0x3c → "PE\0\0"
sections: pe_offset + 24 + size_of_optional_header
each section 40 bytes: name[8], virtual_size, virtual_address,
                        raw_size, raw_ptr
```

For build 101917:

```
.text   va=0x1000      raw=0x400        size~0x13ecd400
.rdata  va=0x13ecf000 raw=0x13ecd800   size~0xc33ac00
.data   va=0x2020a000 raw=0x20208400
imagebase = 0x140000000
```

mapping: `VA = 0x140000000 + (file_offset - raw_ptr) + virtual_address`
(only for offsets inside the .rdata range `0x13ecd800 .. 0x20208400`)

**Step B — find the experiment name offsets**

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

Each name will be found at ~2 offsets — the one inside .rdata is the
string constant (the other is string data of another table)

**Step C — search for back-pointers (x-ref)**

A Rust `&str` is a fat pointer `(ptr: *const u8, len: usize)` — the
experiment table stores the string's VA and its length separately.

```python
import struct
va = IMAGE_BASE + rva_of_name   # see 6.2A
pat = struct.pack('<Q', va)
hits = [m.start() for m in re.finditer(re.escape(pat), data)]
# hits = file offsets of qwords pointing to the name → inside the struct table
```

**Step D — read the struct around the hit**

Dumping qwords around the hit reveals 2 table layouts:

- **Table 1** (stride 0x28): `{name_ptr, name_len, group_ptr,
  group_len, kind, pad}` — **no ID** (it's a registry for UI/
  naming) — skip it
- **Table 2** (stride 0x30): `{name_ptr, name_len, group_ptr,
  group_len, id:u64, pad}` — **id is at +0x20**, a u32-range value
  ← this is the real one

Confirm it's table 2 by: the id value must be in the same range as
the assignment IDs seen in READY (~`0 .. 4.3e9`, e.g. `4240376458`,
`1039409519`) and `name_len` must match the real string length.

**Step E — ready-to-use script**

```python
import struct, re, sys

EXE = r'C:\Users\<user>\AppData\Local\DiscordCanary\phoenix-<ver>\DiscordCanary.exe'
IMG = 0x140000000
# .rdata section of build 101917 — new builds must re-parse the PE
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

> Note: table 2 entries are not contiguous — they are scattered
> (hashbrown-style), so you must search by pointer ref for each name,
> not scan an array directly.

**Results for build 101917:**

| experiment | ID (decimal) | ID (hex) |
|---|---|---|
| 2026-12-phoenix-app-access-desktop | 3746822912 | 0xdf53fb00 |
| 2026-12-phoenix-rollout-desktop | 865574362 | 0x33979dda |
| 2026-11-phoenix-app-access | 437195989 | 0x1a0f14d5 |
| 2026-11-phoenix-rollout | 1687437585 | 0x64944111 |

If IDs change on a new build → rerun the script with the new section
offsets (parse the PE header automatically — see 6.2A).

---

## 7. Step 5 — Run and Verify

```bash
# terminal 1: proxy
cd <repo>/tools
PHX_REWRITE=1 mitmdump --listen-host 127.0.0.1 --listen-port 8080 -s mitm_phoenix.py

# terminal 2: run phoenix
cd <repo>
anvil switch phoenix          # first time / when needed
anvil run --client phoenix
```

**Verify at 3 points:**

1. `tools/ws.jsonl` — find the latest record containing `"READY"`:
   ```json
   {"t":"ws","dir":"to_client","flipped":107,"rw":"ok",...}
   ```
   `flipped` must be > 0 (the first time it was ~107 = 99 flips + 8 injects)
2. `%LOCALAPPDATA%\DiscordCanary-PhoenixData\logs\discord-desktop.log`
   — must **not** contain `"access gate shown blocked"` after boot
   (if it does = rewrite is not working, see troubleshooting)
3. Screen — Discord UI (server list, channels) instead of No Access

**Signs the rewrite is working correctly:**
- `ws.jsonl` has `"rw":"ok"` for every binary to_client frame
- No errors in `mitm_rewrite.log`
- The gateway does not reconnect frequently (stream not broken)

---

## 8. Step 6 — Auto-start (for real-world use)

`anvil run --client phoenix` (CLI) and the Launch button in the GUI
**already handle everything automatically** via `src/proxy.rs`:

1. Before launch:
   - Check whether `127.0.0.1:8080` already has a listener (reuse it
     if so)
   - If not → find `mitmdump` (env `ANVIL_MITMDUMP` →
     `where mitmdump` → `%APPDATA%\Python\Python3xx\Scripts\mitmdump.exe`)
     then spawn it with `-s tools/mitm_phoenix.py` and env
     `PHX_REWRITE=1` (the script is located by walking up from the
     exe path looking for `tools/mitm_phoenix.py`, or specify
     `ANVIL_MITM_SCRIPT`)
   - Read `HKCU\...\Internet Settings` (ProxyEnable/ProxyServer/
     ProxyOverride), save it → set `ProxyEnable=1`,
     `ProxyServer=127.0.0.1:8080`
2. While running: the `ProxyGuard` is kept in the GUI's `children`
   / in `run_gated` of the CLI
3. After Discord exits: the guard drops → restores the original
   proxy (a mitmdump spawned by anvil keeps running — it will be
   reused next time)

Cautions:
- The system proxy affects the whole machine while Phoenix is open —
  it is restored automatically when Phoenix closes
- If anvil-spawned mitmdump hangs around → kill it yourself with
  `taskkill /IM mitmdump.exe`, or leave it (uses a bit of RAM)
- Future option: port the rewriter to Rust inside anvil (its own
  local proxy, no Python dependency) — see TODO below

---

## 9. Troubleshooting

| Symptom | Possible cause | Fix |
|---|---|---|
| `ws.jsonl` has no `"rw":"ok"` | `PHX_REWRITE` not set / zstd missing | export the env, `pip install zstandard` |
| Phoenix disconnects at the gateway | recompress is wrong — original bytes mixed in | must recompress **every** binary frame |
| `flipped=0` on READY | old script (pre-inject) / READY has no apex | restart mitmdump after editing the script |
| Still No Access + `reason=unassigned` | wrong IDs (build changed) or inject didn't reach | re-extract IDs (step 6), check ws.jsonl READY for the IDs |
| Still No Access + other reason | experiment ID is right but variant wrong / gate checks another field | try variant=2,3 or check the new log reason |
| TLS error / connection fail | CA cert not trusted | import `mitmproxy-ca-cert.cer` into the Root store |
| Browser/other apps slow | system proxy sends everything through mitm | normal; turn the proxy off when not in use |

**If the gate still appears after injecting everything:** the gate
may be checking `desktop.client_switch.install_rollout` (a different
field from apex) — this field lives in `device_prefs.json` but the
server overwrites it; if that's the case you need to find the
endpoint that sets it (not found in the logged traffic yet).

---

## 10. Known Limitations

- **Nitro is not unlocked** — the server checks entitlement on every
  request; same for any client
- **IDs may change every build** — Discord updates the binary ~weekly;
  if the experiment table changes you must re-extract (step 6)
- **Variant flipping has side effects** — forcing every experiment to
  treatment may enable unintended features; you can narrow it by
  injecting only
- **"access gate: grants unreadable, push access fails closed"** —
  some push/grant calls may silently fail
- **The proxy must stay up** — if mitmdump dies, Phoenix loses
  access/becomes unusable (depends on client retry behavior)
- **This method is not "official"** — Discord can change the
  protocol/encoding at any time and break it; keep
  `tools/mitm_phoenix.py` around for debugging

---

## Related Files

```
tools/mitm_phoenix.py      ← addon (logging + rewrite)
tools/ws.jsonl             ← websocket frame log (READY, flipped)
tools/flows.jsonl          ← HTTP request/response log
tools/resps/               ← dumped API response bodies
src/proxy.rs               ← anvil: auto-start mitmdump + system proxy guard
src/launch.rs              ← spawn_gated / run_gated
docs/PHOENIX_GATE_BYPASS.md ← this doc
```

## Remaining TODOs

- [x] `anvil run --client phoenix` auto-starts mitmdump + sets/restores
      the system proxy (CLI + GUI)
- [ ] port the rewriter to Rust inside anvil (drop the Python/mitmproxy dependency)
- [ ] detect new builds → automatically re-extract IDs from the binary
- [ ] lighter alternative: binary-patch `access_gate` (requires RE of
      the 565MB binary — harder, but no proxy needed)
