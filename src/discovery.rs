use anyhow::{Context, Result};
use clap::ValueEnum;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    #[value(name = "stable")]
    StableElectron,
    #[value(name = "electron", alias = "canary-electron")]
    CanaryElectron,
    #[value(name = "phoenix")]
    CanaryPhoenix,
}

pub const KINDS: [Kind; 3] = [
    Kind::StableElectron,
    Kind::CanaryElectron,
    Kind::CanaryPhoenix,
];

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::StableElectron => "Discord Stable",
            Self::CanaryElectron => "Canary Electron",
            Self::CanaryPhoenix => "Canary Phoenix",
        }
    }
    pub fn data(self) -> Result<PathBuf> {
        Ok(match self {
            Self::StableElectron => appdata()?.join("discord"),
            Self::CanaryElectron => appdata()?.join("discordcanary"),
            Self::CanaryPhoenix => local_appdata()?.join("DiscordCanary-PhoenixData"),
        })
    }
    pub fn prefs(self) -> Result<PathBuf> {
        Ok(self.data()?.join(if self == Self::CanaryPhoenix {
            "device_prefs.json"
        } else {
            "settings.json"
        }))
    }
}

#[derive(Debug, Clone)]
pub struct DiscordInstall {
    pub kind: Kind,
    pub exe: PathBuf,
    pub version: String,
}

impl std::fmt::Display for DiscordInstall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:<18} v{}  {}",
            self.kind.label(),
            self.version,
            self.exe.display()
        )
    }
}
pub fn local_appdata() -> Result<PathBuf> {
    dirs::data_local_dir().context("Cannot resolve local appdata")
}
fn appdata() -> Result<PathBuf> {
    dirs::data_dir().context("Cannot resolve roaming appdata")
}

#[derive(Default)]
pub struct Inventory {
    pub installs: Vec<DiscordInstall>,
    pub warnings: Vec<String>,
}
impl Inventory {
    pub fn latest(&self, kind: Kind) -> Option<&DiscordInstall> {
        self.installs.iter().find(|i| i.kind == kind)
    }
}

fn version_numbers(s: &str) -> Option<Vec<u64>> {
    s.split('.')
        .map(|n| {
            if n.bytes().all(|b| b.is_ascii_digit()) {
                n.parse().ok()
            } else {
                None
            }
        })
        .collect()
}

pub fn scan() -> Result<Inventory> {
    Ok(scan_at(&local_appdata()?))
}
fn scan_at(local: &Path) -> Inventory {
    let mut result = Inventory::default();
    for kind in KINDS {
        let stable = kind == Kind::StableElectron;
        let folder = local.join(if stable { "Discord" } else { "DiscordCanary" });
        let prefix = if kind == Kind::CanaryPhoenix {
            "phoenix-"
        } else {
            "app-"
        };
        let executable = if stable {
            "Discord.exe"
        } else {
            "DiscordCanary.exe"
        };
        let entries = match std::fs::read_dir(&folder) {
            Ok(dir) => dir,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                result.warnings.push(format!("{}: {e}", folder.display()));
                continue;
            }
        };
        let mut builds = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(v) => v,
                Err(e) => {
                    result.warnings.push(e.to_string());
                    continue;
                }
            };
            let name = entry.file_name();
            let Some(version) = name.to_str().and_then(|v| v.strip_prefix(prefix)) else {
                continue;
            };
            let Some(numbers) = version_numbers(version) else {
                continue;
            };
            let exe = entry.path().join(executable);
            match exe.metadata() {
                Ok(meta) if meta.is_file() => builds.push((
                    numbers,
                    DiscordInstall {
                        kind,
                        exe,
                        version: version.into(),
                    },
                )),
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    result.warnings.push(format!("{}: {e}", exe.display()))
                }
                _ => {}
            }
        }
        builds.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.version.cmp(&a.1.version)));
        result.installs.extend(builds.into_iter().map(|(_, i)| i));
    }
    result.warnings.dedup();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_versions() {
        assert!(version_numbers("1.0.10") > version_numbers("1.0.9"));
        assert!(version_numbers("1.0.9-old").is_none());
        assert!(version_numbers("").is_none());
    }
    #[test]
    fn detects_only_matching_builds() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "anvil-scan-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        for name in ["app-1.0.9", "app-1.0.10", "app-2-old", "phoenix-2.0.1"] {
            let dir = root.join("DiscordCanary").join(name);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("DiscordCanary.exe"), [])?;
        }
        let result = scan_at(&root);
        std::fs::remove_dir_all(root)?;
        assert_eq!(result.installs.len(), 3);
        assert_eq!(
            result.latest(Kind::CanaryElectron).unwrap().version,
            "1.0.10"
        );
        assert!(result.latest(Kind::StableElectron).is_none());
        Ok(())
    }
}
