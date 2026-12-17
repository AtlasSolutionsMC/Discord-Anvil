use crate::discovery::{self, DiscordInstall, Kind};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Identity values harvested from an Electron Discord install, used to make
/// the Rust client present itself as that channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpoofProfile {
    /// "stable" | "canary"
    pub channel: String,
    /// Electron app version, e.g. "1.0.9274"
    pub client_version: String,
    /// sentry dist tag, e.g. "stable-win-x64"
    pub sentry_dist: String,
    /// path of the install we copied from (for reference/refresh)
    pub source_exe: PathBuf,
    pub imported_at_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpoofSource {
    Stable,
    Canary,
}
impl SpoofSource {
    pub fn kind(self) -> Kind {
        match self {
            Self::Stable => Kind::StableElectron,
            Self::Canary => Kind::CanaryElectron,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Discord Stable",
            Self::Canary => "Discord Canary",
        }
    }
}

fn config_path() -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .context("Cannot resolve config dir")?
        .join("anvil")
        .join("spoof.json"))
}

pub fn load() -> Option<SpoofProfile> {
    let path = config_path().ok()?;
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn build_info(install: &DiscordInstall) -> Result<serde_json::Value> {
    // install.exe = ...\app-X.Y.Z\Discord.exe → resources\build_info.json is a sibling dir
    let resources = install
        .exe
        .parent()
        .context("install exe has no parent dir")?
        .join("resources")
        .join("build_info.json");
    let text = std::fs::read_to_string(&resources)
        .with_context(|| format!("Cannot read {}", resources.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text)?;
    ensure!(v.is_object(), "Invalid build_info.json");
    Ok(v)
}

/// Read the Electron install for `source` and store its identity as the
/// active spoof profile.
pub fn import(source: SpoofSource) -> Result<SpoofProfile> {
    let inventory = discovery::scan()?;
    let install = inventory
        .latest(source.kind())
        .with_context(|| format!("{} not detected", source.label()))?;
    let info = build_info(install)?;

    let profile = SpoofProfile {
        channel: info["releaseChannel"]
            .as_str()
            .context("build_info.json missing releaseChannel")?
            .to_string(),
        client_version: info["version"]
            .as_str()
            .context("build_info.json missing version")?
            .to_string(),
        sentry_dist: info["sentryDist"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        source_exe: install.exe.clone(),
        imported_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs(),
    };
    save(&profile)?;
    Ok(profile)
}

fn save(profile: &SpoofProfile) -> Result<()> {
    let path = config_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(profile)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_roundtrip() -> Result<()> {
        let p = SpoofProfile {
            channel: "canary".into(),
            client_version: "1.0.1436".into(),
            sentry_dist: "canary-win-x64".into(),
            source_exe: PathBuf::from("C:/x/DiscordCanary.exe"),
            imported_at_unix: 1,
        };
        let s = serde_json::to_string(&p)?;
        let back: SpoofProfile = serde_json::from_str(&s)?;
        assert_eq!(back.channel, "canary");
        Ok(())
    }
}
