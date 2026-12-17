"""mitmproxy addon: log Discord flows + websocket frames + optionally rewrite experiment flags."""
import json
import os
import time

try:
    import zstandard as zstd
except ImportError:
    zstd = None

LOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "flows.jsonl")
WSLOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ws.jsonl")

# experiment flags that gate Phoenix access - rewrite to "treatment" if found
PHOENIX_FLAGS = [
    "2026-12-phoenix-app-access-desktop",
    "2026-12-phoenix-rollout-desktop",
    "2026-11-phoenix-app-access",
    "2026-11-phoenix-rollout",
    "phoenix-early-access",
]


def _log(rec):
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(json.dumps(rec, ensure_ascii=False) + "\n")


def request(flow):
    host = flow.request.pretty_host
    if "discord" not in host and "discordapp" not in host:
        return
    rec = {
        "t": "req",
        "ts": time.time(),
        "method": flow.request.method,
        "host": host,
        "path": flow.request.path[:300],
    }
    _log(rec)


def response(flow):
    host = flow.request.pretty_host
    if "discord" not in host and "discordapp" not in host:
        return
    body = flow.response.get_text(strict=False) or ""
    hit = any(f in body for f in PHOENIX_FLAGS)
    rec = {
        "t": "res",
        "ts": time.time(),
        "method": flow.request.method,
        "host": host,
        "path": flow.request.path[:300],
        "status": flow.response.status_code,
        "len": len(body),
        "phoenix_flag": hit,
    }
    _log(rec)
    # dump all discord API JSON responses for offline analysis
    if host.endswith("discord.com") and "/api/" in flow.request.path and body:
        bdir = os.path.join(os.path.dirname(LOG), "resps")
        os.makedirs(bdir, exist_ok=True)
        safe = flow.request.path.replace("/", "_").replace("?", "_")[:100]
        with open(os.path.join(bdir, f"{int(time.time()*1000)}_{safe}.txt"), "w", encoding="utf-8", errors="replace") as f:
            f.write(body)
    # save bodies that mention phoenix flags for inspection
    if hit:
        safe = flow.request.path.replace("/", "_")[:120]
        fn = os.path.join(os.path.dirname(LOG), f"body_{int(time.time())}_{safe}.txt")
        with open(fn, "w", encoding="utf-8", errors="replace") as f:
            f.write(body)


def _maybe_zstd(data: bytes) -> bytes:
    if zstd is None or len(data) < 4:
        return data
    # zstd magic: 28 b5 2f fd
    if data[:4] == b"\x28\xb5\x2f\xfd":
        try:
            return zstd.ZstdDecompressor().decompress(data, max_output_size=64 * 1024 * 1024)
        except Exception:
            try:
                dctx = zstd.ZstdDecompressor()
                return dctx.stream_reader(data).read()
            except Exception:
                return data
    # discord zstd-stream may use magicless frames
    if zstd is not None and len(data) > 16:
        try:
            dctx = zstd.ZstdDecompressor(format=zstd.FORMAT_ZSTD1_MAGICLESS)
            return dctx.decompress(data, max_output_size=64 * 1024 * 1024)
        except Exception:
            pass
        try:
            dctx = zstd.ZstdDecompressor(format=zstd.FORMAT_ZSTD1_MAGICLESS)
            return dctx.stream_reader(data).read()
        except Exception:
            pass
    return data


# per-(flow-id,direction) streaming zstd decompressors for discord's zstd-stream gateway
_STREAMS = {}
_STREAM_FMTS = []
_COMPRESSORS = {}
REWRITE = os.environ.get("PHX_REWRITE", "0") == "1"


def _compressor_for(flow):
    key = (id(flow), "to_client")
    if key not in _COMPRESSORS:
        _COMPRESSORS[key] = zstd.ZstdCompressor(level=3).compressobj() if zstd else None
    return _COMPRESSORS[key]


# phoenix experiment names -> apex assignment IDs, recovered from the
# DiscordCanary.exe experiment registry (name -> id table in .rdata)
PHOENIX_IDS = [3746822912, 865574362, 437195989, 1687437585]


def _flip_variants(node, stats):
    """Walk apex_experiments subtree; set variant (entry[1]) to 1 in every
    assignment list and append any missing phoenix experiment IDs."""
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
                        v.append([pid, 1, 0, 1])
                        stats[0] += 1
                        present.add(pid)
            else:
                _flip_variants(v, stats)
    elif isinstance(node, list):
        for v in node:
            _flip_variants(v, stats)


def _maybe_rewrite(flow, dec: bytes):
    """If doc carries apex_experiments, flip all variants to 1 and return modified bytes."""
    if b"apex_experiments" not in dec:
        return dec, 0
    try:
        doc = json.loads(dec)
    except Exception:
        return dec, 0
    stats = [0]

    def find_apex(node):
        if isinstance(node, dict):
            if "apex_experiments" in node:
                return node["apex_experiments"]
            for v in node.values():
                r = find_apex(v)
                if r is not None:
                    return r
        elif isinstance(node, list):
            for v in node:
                r = find_apex(v)
                if r is not None:
                    return r
        return None

    apex = find_apex(doc)
    if apex is None:
        return dec, 0
    _flip_variants(apex, stats)
    if stats[0] == 0:
        return dec, 0
    out = json.dumps(doc, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    return out, stats[0]


def _recompress(flow, doc: bytes):
    cobj = _compressor_for(flow)
    if cobj is None:
        return None
    comp = cobj.compress(doc)
    comp += cobj.flush(zstd.COMPRESSOBJ_FLUSH_BLOCK)
    return comp


def _stream_obj(flow, direction):
    global _STREAM_FMTS
    if not _STREAM_FMTS and zstd is not None:
        _STREAM_FMTS = [zstd.FORMAT_ZSTD1_MAGICLESS, zstd.FORMAT_ZSTD1]
    key = (id(flow), direction)
    st = _STREAMS.get(key)
    if st is None:
        st = {"idx": 0, "obj": None}
        _STREAMS[key] = st
    if st["obj"] is None and _STREAM_FMTS:
        st["obj"] = zstd.ZstdDecompressor(format=_STREAM_FMTS[st["idx"]]).decompressobj()
    return st


def _feed_zstd(flow, direction, raw: bytes):
    """Feed one ws message into the direction's zstd stream; returns decompressed bytes."""
    st = _stream_obj(flow, direction)
    if st["obj"] is None:
        return raw
    try:
        return st["obj"].decompress(raw) or b""
    except Exception:
        # wrong format guess - advance and retry once
        if st["idx"] + 1 < len(_STREAM_FMTS):
            st["idx"] += 1
            st["obj"] = zstd.ZstdDecompressor(format=_STREAM_FMTS[st["idx"]]).decompressobj()
            try:
                return st["obj"].decompress(raw) or b""
            except Exception:
                return b""
        return b""


def websocket_message(flow):
    if "discord" not in flow.request.pretty_host:
        return
    msg = flow.websocket.messages[-1]
    data = msg.content
    if isinstance(data, str):
        raw = data.encode("utf-8", "replace")
    else:
        raw = bytes(data)

    direction = "from_client" if msg.from_client else "to_client"
    dec = raw
    if not raw.startswith(b"{") and not raw.startswith(b"[") and len(raw) > 2:
        out = _feed_zstd(flow, direction, raw)
        if out:
            dec = out

    # rewrite mode: re-emit every to_client compressed doc through our own
    # zstd stream (modified or not) so the client sees one consistent stream
    flipped = 0
    if (
        REWRITE
        and zstd is not None
        and direction == "to_client"
        and not raw.startswith(b"{")
        and not raw.startswith(b"[")
        and len(raw) > 2
    ):
        doc, flipped = _maybe_rewrite(flow, dec)
        comp = _recompress(flow, doc)
        if comp is not None:
            try:
                msg.content = comp
                rec_dir_note = "ok"
            except Exception as e:
                rec_dir_note = f"setfail:{e}"
        else:
            rec_dir_note = "nocompressor"
    else:
        rec_dir_note = "-"

    rec = {
        "t": "ws",
        "ts": time.time(),
        "dir": direction,
        "host": flow.request.pretty_host,
        "opcode": getattr(msg, "opcode", None),
        "raw_len": len(raw),
        "len": len(dec),
        "rw": rec_dir_note,
        "flipped": flipped,
    }
    text = None
    try:
        text = dec.decode("utf-8")
    except Exception:
        pass
    if text is None:
        rec["hex"] = dec[:64].hex()
        # dump raw binary payload for offline decompression experiments
        if len(raw) > 100 and len(raw) < 20 * 1024 * 1024:
            bdir = os.path.join(os.path.dirname(LOG), "wsbin")
            os.makedirs(bdir, exist_ok=True)
            fn = os.path.join(bdir, f"{int(time.time()*1000)}_{msg.from_client}_{len(raw)}.bin")
            with open(fn, "wb") as fh:
                fh.write(raw)
    else:
        rec["text"] = text[:200000]
        for f in PHOENIX_FLAGS:
            if f in text:
                rec["phoenix_flag"] = True
                fn = os.path.join(os.path.dirname(LOG), f"wsflag_{int(time.time()*1000)}.txt")
                with open(fn, "w", encoding="utf-8") as fh:
                    fh.write(text)
                break
    with open(WSLOG, "a", encoding="utf-8") as f:
        f.write(json.dumps(rec, ensure_ascii=False) + "\n")
