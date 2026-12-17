use crate::discovery::DiscordInstall;
use anyhow::{Context, Result};
use std::process::{Child, Command};

pub fn spawn(install: &DiscordInstall) -> Result<Child> {
    let dir = install
        .exe
        .parent()
        .context("Missing installation directory")?;
    Command::new(&install.exe)
        .current_dir(dir.parent().unwrap_or(dir))
        .spawn()
        .with_context(|| format!("Could not launch {}", install.exe.display()))
}

pub fn run(install: &DiscordInstall) -> Result<()> {
    let status = spawn(install)?
        .wait()
        .context("Could not wait for Discord")?;
    anyhow::ensure!(status.success(), "Discord exited with {status}");
    Ok(())
}
