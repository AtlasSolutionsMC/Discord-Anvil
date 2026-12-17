use crate::discovery::DiscordInstall;
use crate::proxy::ProxyGuard;
use anyhow::{Context, Result};
use std::process::{Child, Command};

pub fn spawn(install: &DiscordInstall) -> Result<Child> {
    let dir = install
        .exe
        .parent()
        .context("Missing installation directory")?;
    Command::new(&install.exe)
        .current_dir(dir.parent().unwrap_or(dir))
        .env("DISCORD_ANVIL", "1")
        .spawn()
        .with_context(|| format!("Could not launch {}", install.exe.display()))
}

/// Spawn Discord with the Phoenix access-gate bypass active: starts (or
/// reuses) the local mitm proxy and points the system proxy at it. The
/// returned guard restores the previous proxy settings when dropped —
/// keep it alive for as long as Discord runs.
pub fn spawn_gated(install: &DiscordInstall) -> Result<(Child, ProxyGuard)> {
    let guard = crate::proxy::enable()?;
    match spawn(install) {
        Ok(child) => Ok((child, guard)),
        Err(e) => Err(e),
    }
}

pub fn run(install: &DiscordInstall) -> Result<()> {
    let status = spawn(install)?
        .wait()
        .context("Could not wait for Discord")?;
    anyhow::ensure!(status.success(), "Discord exited with {status}");
    Ok(())
}

pub fn run_gated(install: &DiscordInstall) -> Result<()> {
    let (mut child, guard) = spawn_gated(install)?;
    let status = child.wait().context("Could not wait for Discord")?;
    drop(guard);
    anyhow::ensure!(status.success(), "Discord exited with {status}");
    Ok(())
}
