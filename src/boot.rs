//! Zero-action Phoenix boot: scan for the Phoenix build, bring up the
//! mitm bypass, launch Discord, then release the system proxy once the
//! access-gate rewrite has been seen on the gateway websocket.

use crate::{discovery, launch, proxy, state};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const ADDON: &str = include_str!("../tools/mitm_phoenix.py");

fn exe_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .context("exe has no parent dir")?
        .to_path_buf())
}

/// Make sure tools/mitm_phoenix.py sits next to the exe so proxy.rs can
/// find it; embed a copy so the exe is self-contained.
fn ensure_addon() -> Result<PathBuf> {
    let tools = exe_dir()?.join("tools");
    fs::create_dir_all(&tools)?;
    let script = tools.join("mitm_phoenix.py");
    if !script.exists() {
        fs::write(&script, ADDON).context("Cannot write mitm addon")?;
    }
    Ok(script)
}

fn desktop_shortcut(exe: &Path) -> Result<()> {
    let desktop = dirs::desktop_dir().context("Cannot resolve desktop dir")?;
    let lnk = desktop.join("Discord Phoenix.lnk");
    let workdir = exe.parent().unwrap_or(exe).display().to_string();
    let icon = exe
        .parent()
        .unwrap_or(exe)
        .join("discordph.ico");
    let icon_arg = if icon.exists() {
        format!("$s.IconLocation='{}';", icon.display())
    } else {
        String::new()
    };
    let ps = format!(
        "$ws=New-Object -ComObject WScript.Shell;\
         $s=$ws.CreateShortcut('{}');\
         $s.TargetPath='{}';\
         $s.WorkingDirectory='{workdir}';\
         {icon_arg}\
         $s.Description='Launch Discord Phoenix (Anvil bypass)';\
         $s.Save()",
        lnk.display(),
        exe.display()
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .status()?;
    ensure!(status.success(), "Could not create desktop shortcut");
    Ok(())
}

/// Trust the mitmproxy CA in the CurrentUser root store so Discord accepts
/// the intercepted TLS connections. No admin rights needed.
fn trust_mitm_ca() -> Result<()> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let cer = PathBuf::from(&home).join(".mitmproxy").join("mitmproxy-ca-cert.cer");
    if !cer.exists() {
        return Ok(());
    }
    let status = Command::new("certutil")
        .args(["-user", "-addstore", "-f", "Root"])
        .arg(&cer)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if !status.success() {
        eprintln!("Warning: could not trust mitmproxy CA certificate");
    }
    Ok(())
}

fn wslog_flipped(path: &Path, offset: u64) -> Result<bool> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    if meta.len() <= offset {
        return Ok(false);
    }
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    let mut buf = String::new();
    f.read_to_string(&mut buf)?;
    for line in buf.lines() {
        if !line.contains("\"flipped\"") {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            if v["flipped"].as_u64().unwrap_or(0) > 0 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn run() -> Result<()> {
    let exe = std::env::current_exe()?;
    let script = ensure_addon()?;
    let wslog = script.with_file_name("ws.jsonl");

    let inventory = discovery::scan()?;
    for w in &inventory.warnings {
        eprintln!("Warning: {w}");
    }
    let install = state::resolve(&inventory, discovery::Kind::CanaryPhoenix)
        .context("Discord Canary Phoenix not detected")?;
    println!("Found: {install}");

    desktop_shortcut(&exe)?;
    println!("Desktop shortcut ready: Discord Phoenix");

    println!("Starting local proxy...");
    let guard = proxy::enable()?;
    trust_mitm_ca()?;

    println!("Launching Discord...");
    let child = launch::spawn(&install)?;
    let offset = fs::metadata(&wslog).map(|m| m.len()).unwrap_or(0);

    let deadline = Instant::now() + Duration::from_secs(120);
    let mut passed = false;
    while Instant::now() < deadline {
        if wslog_flipped(&wslog, offset)? {
            passed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    // Restores the previous system proxy settings. The mitmdump child is
    // not killed, so Discord's open proxied connections stay alive.
    drop(guard);
    drop(child);

    if passed {
        println!("Access gate bypassed — proxy released, enjoy.");
    } else {
        println!("No gate rewrite seen within 120s; proxy still released.");
        println!("Check {} for details.", wslog.display());
    }
    Ok(())
}
