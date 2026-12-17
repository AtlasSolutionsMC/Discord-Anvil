# Anvil 0.2.1

Anvil is an unofficial Windows x64 launcher for installed copies of Discord Stable, Canary Electron, and Canary Phoenix. It can also compare and copy selected local settings between clients.

**[Download Anvil for Windows x64](https://github.com/AtlasSolutionsMC/Discord-Anvil/releases/download/v0.2.1/Anvil-0.2.1-windows-x64.zip)** · [Release notes and SHA-256](https://github.com/AtlasSolutionsMC/Discord-Anvil/releases/tag/v0.2.1)

## Getting started

1. Download the Windows ZIP from **Releases** and extract it to a folder you can write to. The GitHub source archives contain source code only.
2. Open `anvil.exe`. The Launcher opens immediately. No installer, administrator access, or Rust toolchain is required. On first launch you pick which Electron Discord install to mirror.
3. Choose an installed build and select **Launch**. If the list is empty, install [Discord](https://discord.com/download) or Discord Canary, then select **Refresh**. Anvil keeps your selection as long as that build is still installed.

Anvil launches the local executable directly. It does not install Discord or grant Phoenix access by itself — Discord determines which builds and features your account can use. Anvil is independent of Discord.

Choose **Canary default** to change which installed client the Canary launcher should open next time. Close Canary first. The change persists after you remove Anvil.

## Import client profile

On first launch Anvil asks you to pick an Electron install (Discord Stable or Discord Canary) whose client identity it should mirror. The imported profile is stored in your user config and reused on later launches.

## Phoenix access gate bypass

Launching **Canary Phoenix** through Anvil automatically:

1. Starts a local `mitmdump` proxy on `127.0.0.1:8080` (requires `pip install mitmproxy zstandard` once, plus the mitmproxy CA certificate installed in the Windows Root store).
2. Rewrites the gateway READY payload so Phoenix sees the experiment assignments it needs (see [docs/PHOENIX_GATE_BYPASS.md](docs/PHOENIX_GATE_BYPASS.md)).
3. Points the Windows system proxy at the local proxy while Phoenix runs and restores your previous proxy settings when it exits.

If `mitmdump` is already listening on port 8080 Anvil reuses it. You can override the binary and addon paths with `ANVIL_MITMDUMP` and `ANVIL_MITM_SCRIPT`.

## Import settings

1. Exit both Discord clients, including any system tray instances.
2. Open **Import settings**, choose **From** and **To**, then select **Compare**.
3. Review **Current destination** and **New value**. Check only the changes you want, then select **Import selected**.

Only changed values with supported types on both sides are selectable. A dash means a setting is missing or unsupported. Run each client at least once to create its settings file.

- All clients support window position, size, and maximized or minimized state when present. Numeric values are rounded to integers.
- Between Electron clients, Anvil can also copy background color, audio subsystem, and hardware acceleration.
- Imports reformat the destination JSON. Anvil does not transfer login credentials, cookies, tokens, or Chromium databases.

Before overwriting an existing file, Anvil saves its full contents beside it as `originalname.timestamp-process.bak`. **Keep backups private.** They may contain account data. To restore one, close Discord and replace the original file with the backup, keeping the original filename.

## Verify a download

Download the ZIP and `SHA256SUMS.txt` from the same release. In PowerShell, run the following in your download folder and compare the ZIP hash with the matching line in the checksum file. The executable is unsigned.

```powershell
Get-FileHash .\Anvil-0.2.1-windows-x64.zip -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

## Command line

```powershell
.\anvil.exe --help
.\anvil.exe scan
.\anvil.exe status
.\anvil.exe run --client stable
.\anvil.exe switch electron
.\anvil.exe prefs-diff --from stable --to phoenix
.\anvil.exe prefs-import --from stable --to phoenix --key width,height
```

The import example previews changes. Add `--apply` only after closing Discord and reviewing the preview. The `switch` command writes the Canary default immediately.

## Build from source

Install Rust through rustup. In the project directory, run these commands in PowerShell.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --component rustfmt --component clippy
cargo +stable-x86_64-pc-windows-gnu fmt -- --check
.\build.cmd test --locked
.\build.cmd clippy --all-targets --locked -- -D warnings
.\build.cmd build --release --locked
```

The executable is in `target\x86_64-pc-windows-gnu\release`. Maintainers can run `python tools/package.py` with Python 3.10+ after building to create the ZIP and checksums in `dist`. The packager includes only the executable, quick start, and dependency notices.

[Architecture and limitations](docs/ARCHITECTURE.md)
