//! Local MITM proxy management for the Phoenix access-gate bypass.
//!
//! `anvil run --client phoenix` needs three things outside the Discord
//! process: a running mitmdump with `tools/mitm_phoenix.py`, the PHX_REWRITE
//! env var, and the WinHTTP system proxy pointed at 127.0.0.1:8080. This
//! module handles all three and restores the proxy when dropped.

use anyhow::{Context, Result};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PROXY_ADDR: &str = "127.0.0.1:8080";
const REG_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// Old system-proxy values captured before we override them.
#[derive(Debug, Default)]
struct ProxyState {
    enable: Option<String>,
    server: Option<String>,
    override_: Option<String>,
}

/// Keeps the system proxy pointed at the local mitm while alive.
/// Dropping it restores the previous proxy settings.
pub struct ProxyGuard {
    previous: ProxyState,
    _mitm: Option<Child>,
}

fn reg_query(value: &str) -> Option<String> {
    let out = Command::new("reg")
        .args(["query", REG_KEY, "/v", value])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|l| l.split_whitespace().last().map(str::to_string))
}

fn reg_set(value: &str, data: &str, kind: &str) -> Result<()> {
    let status = Command::new("reg")
        .args(["add", REG_KEY, "/v", value, "/t", kind, "/d", data, "/f"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    anyhow::ensure!(status.success(), "reg add {value} failed");
    Ok(())
}

fn proxy_listening() -> bool {
    TcpStream::connect_timeout(
        &PROXY_ADDR.parse().unwrap(),
        Duration::from_millis(500),
    )
    .is_ok()
}

fn find_mitmdump() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ANVIL_MITMDUMP") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    // exe-adjacent bundled binary (shipped inside DiscordAnvil-Setup)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["mitmdump-bin.exe", "mitmdump.exe"] {
                let p = dir.join(name);
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    // `where` covers PATH installs
    if let Ok(out) = Command::new("where").arg("mitmdump").output() {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    // pip --user installs land in the roaming Scripts dir
    if let Ok(appdata) = std::env::var("APPDATA") {
        for ver in ["Python313", "Python312", "Python311", "Python310"] {
            let p = Path::new(&appdata)
                .join("Python")
                .join(ver)
                .join("Scripts")
                .join("mitmdump.exe");
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

fn find_addon_script() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ANVIL_MITM_SCRIPT") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    // walk up from the anvil exe looking for tools/mitm_phoenix.py
    let mut dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    for _ in 0..8 {
        let candidate = dir.join("tools").join("mitm_phoenix.py");
        if candidate.exists() {
            return Some(candidate);
        }
        dir = dir.parent()?.to_path_buf();
    }
    None
}

/// Ensure mitmdump is listening on 127.0.0.1:8080 with the rewrite addon.
/// Returns the child if anvil spawned it (kept alive by the caller).
fn ensure_mitmproxy() -> Result<Option<Child>> {
    if proxy_listening() {
        return Ok(None);
    }
    let exe = find_mitmdump().context(
        "mitmdump not found — install mitmproxy (pip install mitmproxy) \
         or set ANVIL_MITMDUMP",
    )?;
    let script = find_addon_script().context(
        "mitm_phoenix.py not found — set ANVIL_MITM_SCRIPT to its path",
    )?;
    let child = Command::new(exe)
        .args([
            "--listen-host".to_string(),
            "127.0.0.1".to_string(),
            "--listen-port".to_string(),
            "8080".to_string(),
            "-s".to_string(),
            script.display().to_string(),
        ])
        .env("PHX_REWRITE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not start mitmdump")?;
    // wait for the listener to come up
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(250));
        if proxy_listening() {
            return Ok(Some(child));
        }
    }
    anyhow::bail!("mitmdump started but 127.0.0.1:8080 never came up");
}

/// Point the WinHTTP system proxy at the local mitm and return a guard
/// that restores the previous settings on drop.
pub fn enable() -> Result<ProxyGuard> {
    let mitm = ensure_mitmproxy()?;
    let previous = ProxyState {
        enable: reg_query("ProxyEnable"),
        server: reg_query("ProxyServer"),
        override_: reg_query("ProxyOverride"),
    };
    reg_set("ProxyEnable", "1", "REG_DWORD")?;
    reg_set("ProxyServer", PROXY_ADDR, "REG_SZ")?;
    Ok(ProxyGuard {
        previous,
        _mitm: mitm,
    })
}

impl Drop for ProxyGuard {
    fn drop(&mut self) {
        if let Some(v) = &self.previous.enable {
            let _ = reg_set("ProxyEnable", v, "REG_DWORD");
        }
        if let Some(v) = &self.previous.server {
            let _ = reg_set("ProxyServer", v, "REG_SZ");
        }
        if let Some(v) = &self.previous.override_ {
            let _ = reg_set("ProxyOverride", v, "REG_SZ");
        }
    }
}

