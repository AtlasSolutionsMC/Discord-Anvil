# Anvil 0.2

A manager for Discord Stable, Canary Electron, and Canary Phoenix on Windows x64

## Getting Started

Open `anvil.exe` to open the Launcher, select a version from the cards, and press Launch to start it directly — or select "Canary default" to choose which client is launched by the Canary launcher on next start. The Refresh button rescans and keeps the current selection as long as the same files are still found

## Migrating Settings

1. Close both Discord clients, including those in the system tray, to prevent overwrite
2. Open Import settings, choose From and To, then press Compare
3. Check Current destination values against New value and select only the entries you want. Press Import selected

Only values that exist and pass type checking on both sides are supported. A dash indicates a missing value or unsupported entry

- For every pair, window position, size, and maximized state are supported. Coordinates and sizes are rounded to integers
- Between the two Electron clients, background color, audio subsystem, and hardware acceleration are supported when matching keys exist
- Account data, cookies, tokens, and Chromium LevelDB are not migrated, and Discord binaries are not modified

When an existing file is overwritten, the full file is backed up as `originalname.timestamp-process.bak` in the same folder. To restore, close Discord and copy the backup back to its original name. **Keep the backup private**, because the original file may contain account data. Imports reformat the JSON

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

The last command is an example only. After reviewing it, add `--apply` to write for real. The prefs-diff command defaults to phoenix to electron

## Build

Install Rust stable for Windows GNU, then use the script that invokes the toolchain's linker directly

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
.\build.cmd
.\build.cmd test --locked
.\build.cmd clippy --all-targets --locked -- -D warnings
.\build.cmd build --release --locked
```

Output files are located in `target\x86_64-pc-windows-gnu\debug` or `release`. If a full MinGW-w64 already exists in PATH, you can run `cargo +stable-x86_64-pc-windows-gnu build --locked` directly

[Architecture and limitations](docs/ARCHITECTURE.md)
