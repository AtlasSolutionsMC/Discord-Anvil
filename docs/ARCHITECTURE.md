# Anvil 0.2.1 — Windows x64

| Client | Program location under %LOCALAPPDATA% | Settings file |
| --- | --- | --- |
| Stable | Discord/app-<version>/Discord.exe | %APPDATA%/discord/settings.json |
| Canary Electron | DiscordCanary/app-<version>/DiscordCanary.exe | %APPDATA%/discordcanary/settings.json |
| Canary Phoenix | DiscordCanary/phoenix-<version>/DiscordCanary.exe | %LOCALAPPDATA%/DiscordCanary-PhoenixData/device_prefs.json |

- discovery scans real files, sorts version numbers part by part from highest to lowest, skips folders with suffixes, and reports folders that cannot be accessed
- state uses toml_edit to read and write the top-level distribution key in DiscordCanary/launcher_settings.toml. Allowed values are phoenix and electron. A missing file or key is treated as electron. A malformed format is reported as an error
- launch starts each client directly without a proxy or imported profile. The CLI waits for the exit code. The GUI polls the child process state periodically. Handoff to an already-running Discord process may cause the first process to exit quickly
- patch converts Electron's WINDOW_BOUNDS, IS_MAXIMIZED and IS_MINIMIZED to match Phoenix's desktop.window_state, which may be JSON nested inside a string, while preserving other fields in the original object. Supported Electron-specific keys are BACKGROUND_COLOR, audioSubsystem, and enableHardwareAcceleration
- storage writes a temporary file in the same folder, compares data against what was opened, backs up the existing data before replacing the file, and uses a hard link if no file exists yet. Suitable for NTFS. The check is not a Discord lock, so the program should be closed while saving
- gui uses eframe/egui. The CLI uses clap. Both call the same library
- tools/dlltool.rs is a build helper for build.cmd on Windows x64. It uses rust-lld to create an import library from a .def file, so the project does not need to specify any particular user's gcc path

Paths and data formats are Discord-internal details and may change between versions. Comparison only applies to known JSON. It does not read account data from Chromium databases and does not enable settings that are absent on the destination
