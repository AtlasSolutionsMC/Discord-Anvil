//! DiscordAnvil-Setup: single-file bootstrapper.
//!
//! 1. Extracts the embedded payload (DiscordAnvil.exe + mitmdump-bin.exe +
//!    discordph.ico) into %LOCALAPPDATA%\Discord-Anvil.
//! 2. Ensures Discord Canary with a Phoenix build is installed
//!    (downloads the Canary installer if needed, requests the Phoenix
//!    distro via launcher_settings.toml otherwise).
//! 3. Runs DiscordAnvil.exe, which creates the desktop shortcut, brings up
//!    the mitm bypass, launches Discord, and releases the proxy.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

const PAYLOAD_ZIP: &[u8] = include_bytes!("../payload.zip");
const PAYLOAD_VER: &str = "0.2.2";
const CANARY_URL: &str = "https://discord.com/api/download/canary?platform=win";

fn local_appdata() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA missing"))
}

fn payload_dir() -> PathBuf {
    local_appdata().join("Discord-Anvil")
}

fn payload_exe() -> PathBuf {
    payload_dir().join("DiscordAnvil.exe")
}

fn log(msg: &str) {
    println!("[Discord-Anvil] {msg}");
}

fn fail(msg: &str) -> ! {
    eprintln!("[Discord-Anvil] ERROR: {msg}");
    std::process::exit(1);
}

fn extract_payload() {
    let dir = payload_dir();
    let marker = dir.join(".payload-ver");
    if marker
        .exists()
        .then(|| fs::read_to_string(&marker).unwrap_or_default().trim() == PAYLOAD_VER)
        .unwrap_or(false)
        && payload_exe().exists()
    {
        log("Payload already installed.");
        return;
    }
    log("Extracting payload...");
    fs::create_dir_all(&dir).unwrap_or_else(|e| fail(&format!("mkdir {}: {e}", dir.display())));
    let tmp = std::env::temp_dir().join(format!("da-payload-{}.zip", std::process::id()));
    fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(PAYLOAD_ZIP))
        .unwrap_or_else(|e| fail(&format!("write {}: {e}", tmp.display())));
    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                tmp.display(),
                dir.display()
            ),
        ])
        .status()
        .unwrap_or_else(|e| fail(&format!("powershell: {e}")));
    let _ = fs::remove_file(&tmp);
    if !status.success() {
        fail("Could not extract payload archive");
    }
    fs::write(&marker, PAYLOAD_VER).ok();
    log("Payload ready.");
}

fn dir_has_exe(dir: &Path, prefix: &str, exe: &str) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let n = e.file_name();
        let n = n.to_string_lossy();
        n.starts_with(prefix) && e.path().join(exe).is_file()
    })
}

fn has_phoenix() -> bool {
    dir_has_exe(&local_appdata().join("DiscordCanary"), "phoenix-", "DiscordCanary.exe")
}

fn has_canary() -> bool {
    let base = local_appdata().join("DiscordCanary");
    base.join("Update.exe").exists()
        || dir_has_exe(&base, "app-", "DiscordCanary.exe")
}

fn download_canary() {
    log("Discord Canary not found — downloading installer...");
    let tmp = std::env::temp_dir().join("DiscordCanarySetup.exe");
    let ok = Command::new("curl.exe")
        .args(["-L", "-sS", "-o"])
        .arg(&tmp)
        .arg(CANARY_URL)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok || !tmp.exists() {
        fail("Could not download Discord Canary installer");
    }
    log("Running Discord Canary installer...");
    Command::new(&tmp).spawn().ok();
    // Squirrel installs per-user; poll for the app folder
    let deadline = Instant::now() + Duration::from_secs(300);
    while Instant::now() < deadline {
        if has_canary() {
            return;
        }
        sleep(Duration::from_secs(3));
    }
    fail("Discord Canary install timed out");
}

fn set_distribution_phoenix() {
    let path = local_appdata()
        .join("DiscordCanary")
        .join("launcher_settings.toml");
    let old = fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::new();
    let mut replaced = false;
    for line in old.lines() {
        if !replaced && line.trim_start().starts_with("distribution") {
            out.push_str("distribution = \"phoenix\"\n");
            replaced = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !replaced {
        out.push_str("distribution = \"phoenix\"\n");
    }
    fs::write(&path, out).ok();
}

fn trigger_phoenix_fetch() {
    let base = local_appdata().join("DiscordCanary");
    // nudge the Squirrel updater to fetch the phoenix distro
    if let Ok(entries) = fs::read_dir(&base) {
        for e in entries.flatten() {
            let p = e.path().join("Update.exe");
            if p.exists() {
                Command::new(&p).spawn().ok();
                break;
            }
        }
    }
    // also try launching the newest electron build once — the updater
    // resolves the configured distribution on start
    let mut best: Option<PathBuf> = None;
    if let Ok(entries) = fs::read_dir(&base) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("app-") {
                let exe = e.path().join("DiscordCanary.exe");
                if exe.exists() && best.as_ref().map(|b| b < &exe).unwrap_or(true) {
                    best = Some(exe);
                }
            }
        }
    }
    if let Some(exe) = best {
        Command::new(exe).spawn().ok();
    }
}

fn ensure_discord() {
    if !has_canary() {
        download_canary();
    }
    if has_phoenix() {
        log("Discord Canary Phoenix found.");
        return;
    }
    log("Requesting Phoenix distro...");
    set_distribution_phoenix();
    trigger_phoenix_fetch();
    let deadline = Instant::now() + Duration::from_secs(300);
    while Instant::now() < deadline {
        if has_phoenix() {
            log("Phoenix build installed.");
            return;
        }
        sleep(Duration::from_secs(3));
    }
    fail(
        "Phoenix build did not appear. Open Discord Canary once, enable Phoenix, then run this again.",
    );
}

fn main() {
    println!("============================================");
    println!("   Discord-Anvil Setup  v{PAYLOAD_VER}");
    println!("============================================");
    extract_payload();
    ensure_discord();
    log("Launching Discord-Anvil...");
    Command::new(payload_exe())
        .current_dir(payload_dir())
        .spawn()
        .unwrap_or_else(|e| fail(&format!("run DiscordAnvil.exe: {e}")));
}
