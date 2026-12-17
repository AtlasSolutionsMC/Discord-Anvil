use crate::{
    discovery::{self, DiscordInstall, Inventory, Kind},
    storage,
};
use anyhow::{bail, ensure, Context, Result};
use std::path::PathBuf;
use toml_edit::DocumentMut;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Distribution {
    Electron,
    Phoenix,
}
impl Distribution {
    pub fn name(self) -> &'static str {
        match self {
            Self::Phoenix => "phoenix",
            Self::Electron => "electron",
        }
    }
    pub fn kind(self) -> Kind {
        match self {
            Self::Phoenix => Kind::CanaryPhoenix,
            Self::Electron => Kind::CanaryElectron,
        }
    }
}

fn path() -> Result<PathBuf> {
    Ok(discovery::local_appdata()?
        .join("DiscordCanary")
        .join("launcher_settings.toml"))
}

fn parse(text: &str) -> Result<DocumentMut> {
    text.trim_start_matches('\u{feff}')
        .parse()
        .context("Invalid launcher_settings.toml")
}
fn distribution(doc: &DocumentMut) -> Result<Distribution> {
    match doc.get("distribution") {
        None => Ok(Distribution::Electron),
        Some(item) => match item.as_str() {
            Some("phoenix") => Ok(Distribution::Phoenix),
            Some("electron") => Ok(Distribution::Electron),
            _ => bail!("Unknown distribution in launcher_settings.toml"),
        },
    }
}
pub fn active_distribution() -> Result<Distribution> {
    distribution(&parse(&storage::read(&path()?)?.unwrap_or_default())?)
}

fn updated(text: &str, target: Distribution) -> Result<String> {
    let mut doc = parse(text)?;
    if let Some(item) = doc.get_mut("distribution") {
        ensure!(item.is_str(), "Expected a string for distribution");
        if item.as_str() == Some(target.name()) {
            return Ok(text.into());
        }
        let value = item.as_value_mut().context("Expected a value")?;
        let decor = value.decor().clone();
        *value = target.name().into();
        *value.decor_mut() = decor;
    } else {
        doc["distribution"] = toml_edit::value(target.name());
    }
    let mut result = doc.to_string();
    if text.starts_with('\u{feff}') {
        result.insert(0, '\u{feff}');
    }
    if text.contains("\r\n") {
        result = result.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    ensure!(
        distribution(&parse(&result)?)? == target,
        "Invalid launcher settings"
    );
    Ok(result)
}

pub fn set_distribution(target: Distribution) -> Result<Option<PathBuf>> {
    resolve(&discovery::scan()?, target.kind())?;
    let path = path()?;
    let old = storage::read(&path)?;
    let new = updated(old.as_deref().unwrap_or_default(), target)?;
    storage::replace(&path, old.as_deref(), &new)
}

pub fn resolve(inventory: &Inventory, kind: Kind) -> Result<&DiscordInstall> {
    inventory.latest(kind).with_context(|| {
        format!(
            "{} not detected. {}",
            kind.label(),
            inventory.warnings.join(" ")
        )
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_other_keys_and_comments() -> Result<()> {
        let input="\u{feff}distribution_hint = 1\r\ndistribution = 'electron' # custom\r\n[ui]\r\ndistribution = 'other'\r\n";
        let output = updated(input, Distribution::Phoenix)?;
        assert_eq!(output, input.replace("'electron'", "\"phoenix\""));
        assert_eq!(distribution(&parse(&output)?)?, Distribution::Phoenix);
        Ok(())
    }
    #[test]
    fn adds_at_top_level() -> Result<()> {
        let out = updated("[ui]\nmode='dark'\n", Distribution::Phoenix)?;
        assert_eq!(parse(&out)?["ui"]["mode"].as_str(), Some("dark"));
        assert_eq!(distribution(&parse("")?)?, Distribution::Electron);
        Ok(())
    }
    #[test]
    fn rejects_bad_settings() {
        assert!(updated("bad [", Distribution::Electron).is_err());
        assert!(updated("distribution=3", Distribution::Phoenix).is_err());
        assert!(resolve(&Inventory::default(), Kind::CanaryPhoenix).is_err());
    }
}
