use crate::{discovery::Kind, storage};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;

pub fn preview(s: &str) -> String {
    match s.char_indices().nth(80) {
        Some((end, _)) => format!("{}…", &s[..end]),
        None => s.to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Field {
    Width,
    Height,
    X,
    Y,
    Maximized,
    Minimized,
    Background,
    Audio,
    HardwareAcceleration,
}
impl Field {
    pub fn name(self) -> &'static str {
        match self {
            Self::Width => "width",
            Self::Height => "height",
            Self::X => "x",
            Self::Y => "y",
            Self::Maximized => "maximized",
            Self::Minimized => "minimized",
            Self::Background => "background",
            Self::Audio => "audio",
            Self::HardwareAcceleration => "hardware-acceleration",
        }
    }
    fn key(self, phoenix: bool) -> &'static str {
        match self {
            Self::Maximized if !phoenix => "IS_MAXIMIZED",
            Self::Minimized if !phoenix => "IS_MINIMIZED",
            Self::Background => "BACKGROUND_COLOR",
            Self::Audio => "audioSubsystem",
            Self::HardwareAcceleration => "enableHardwareAcceleration",
            _ => self.name(),
        }
    }
    fn window(self, phoenix: bool) -> bool {
        matches!(self, Self::Width | Self::Height | Self::X | Self::Y)
            || (phoenix && matches!(self, Self::Maximized | Self::Minimized))
    }
    fn normalize(self, v: &Value) -> Option<Value> {
        Some(match self {
            Self::X | Self::Y | Self::Width | Self::Height => {
                let n = v.as_f64()?.round();
                let min = match self {
                    Self::Width => 320.,
                    Self::Height => 200.,
                    _ => -100000.,
                };
                if !(min..=100000.).contains(&n) {
                    return None;
                }
                json!(n as i64)
            }
            Self::Maximized | Self::Minimized | Self::HardwareAcceleration => json!(v.as_bool()?),
            Self::Background => {
                let hex = v.as_str()?.strip_prefix('#')?;
                if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                v.clone()
            }
            Self::Audio => {
                if !matches!(
                    v.as_str()?,
                    "standard" | "legacy" | "experimental" | "default"
                ) {
                    return None;
                }
                v.clone()
            }
        })
    }
}

struct Profile {
    root: Value,
    window: Value,
    phoenix: bool,
    encoded: bool,
}
impl Profile {
    fn parse(kind: Kind, text: &str) -> Result<Self> {
        let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        ensure!(root.is_object(), "Expected a JSON settings object");
        let phoenix = kind == Kind::CanaryPhoenix;
        let raw = &root[if phoenix {
            "desktop.window_state"
        } else {
            "WINDOW_BOUNDS"
        }];
        let encoded = phoenix && raw.is_string();
        let window = if encoded {
            serde_json::from_str(raw.as_str().unwrap()).context("Invalid Phoenix window state")?
        } else {
            raw.clone()
        };
        ensure!(
            window.is_null() || window.is_object(),
            "Invalid window settings"
        );
        Ok(Self {
            root,
            window,
            phoenix,
            encoded,
        })
    }
    fn get(&self, field: Field) -> Option<Value> {
        let obj = if field.window(self.phoenix) {
            &self.window
        } else {
            &self.root
        };
        field.normalize(&obj[field.key(self.phoenix)])
    }
    fn set(&mut self, field: Field, v: Value) {
        let obj = if field.window(self.phoenix) {
            &mut self.window
        } else {
            &mut self.root
        };
        obj[field.key(self.phoenix)] = v;
    }
    fn finish(mut self, window_changed: bool) -> Result<String> {
        if window_changed {
            let key = if self.phoenix {
                "desktop.window_state"
            } else {
                "WINDOW_BOUNDS"
            };
            self.root[key] = if self.encoded {
                Value::String(serde_json::to_string(&self.window)?)
            } else {
                self.window
            };
        }
        Ok(serde_json::to_string_pretty(&self.root)?)
    }
}

pub struct Row {
    pub field: Field,
    pub source: Option<Value>,
    pub target: Option<Value>,
    pub selected: bool,
}
impl Row {
    pub fn available(&self) -> bool {
        self.source.is_some() && self.target.is_some() && self.source != self.target
    }
    pub fn display(v: &Option<Value>) -> String {
        v.as_ref()
            .map(|v| preview(&v.to_string()))
            .unwrap_or_else(|| "—".into())
    }
}

pub struct Diff {
    pub rows: Vec<Row>,
    source: Kind,
    target: Kind,
    before: String,
    input: String,
}

fn load(kind: Kind) -> Result<String> {
    let path = kind.prefs()?;
    storage::read(&path)?.with_context(|| {
        format!(
            "Missing {}. Start this client once and close it.",
            path.display()
        )
    })
}

impl Diff {
    pub fn read(source: Kind, target: Kind) -> Result<Self> {
        ensure!(source != target, "Select two different clients");
        Self::compare(source, target, load(source)?, load(target)?)
    }
    pub fn compare(source: Kind, target: Kind, input: String, before: String) -> Result<Self> {
        let a = Profile::parse(source, &input).context("Cannot parse source settings")?;
        let b = Profile::parse(target, &before).context("Cannot parse destination settings")?;
        let mut fields = vec![
            Field::Width,
            Field::Height,
            Field::X,
            Field::Y,
            Field::Maximized,
            Field::Minimized,
        ];
        if !a.phoenix && !b.phoenix {
            fields.extend([Field::Background, Field::Audio, Field::HardwareAcceleration]);
        }
        let rows = fields
            .into_iter()
            .map(|field| Row {
                field,
                source: a.get(field),
                target: b.get(field),
                selected: false,
            })
            .collect();
        Ok(Self {
            rows,
            source,
            target,
            before,
            input,
        })
    }
    fn merge(&self) -> Result<String> {
        let mut profile = Profile::parse(self.target, &self.before)?;
        let source = Profile::parse(self.source, &self.input)?;
        let mut changed = false;
        let mut window = false;
        for row in self.rows.iter().filter(|r| r.selected) {
            ensure!(row.available(), "Unavailable field: {}", row.field.name());
            let value = source.get(row.field).context("Invalid value")?;
            window |= row.field.window(profile.phoenix);
            profile.set(row.field, value);
            changed = true;
        }
        ensure!(changed, "Select at least one changed setting");
        let mut text = profile.finish(window)?;
        if self.before.starts_with('\u{feff}') {
            text.insert(0, '\u{feff}');
        }
        if self.before.contains("\r\n") {
            text = text.replace('\n', "\r\n");
        }
        Ok(text)
    }
    pub fn apply(&self) -> Result<PathBuf> {
        ensure!(
            load(self.source)? == self.input,
            "Source settings changed. Compare again."
        );
        let updated = self.merge()?;
        storage::replace(&self.target.prefs()?, Some(&self.before), &updated)?
            .context("No settings changed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;
    const ELECTRON: &str =
        r#"{"WINDOW_BOUNDS":{"width":1200,"height":700},"IS_MAXIMIZED":false,"other":42}"#;
    const PHOENIX: &str = r#"{"desktop.window_state":"{\"width\":950.5,\"height\":788,\"maximized\":true,\"display\":\"keep\"}","private":"unchanged"}"#;
    #[test]
    fn unicode_preview() {
        let text = format!("{}🙂ไทย", "a".repeat(79));
        assert_eq!(preview(&text), format!("{}🙂…", "a".repeat(79)));
        assert_eq!(preview(&"ก".repeat(80)), "ก".repeat(80));
    }
    #[test]
    fn from_phoenix() -> Result<()> {
        let mut d = Diff::compare(
            CanaryPhoenix,
            StableElectron,
            PHOENIX.into(),
            ELECTRON.into(),
        )?;
        assert!(d.merge().is_err());
        d.rows[0].selected = true;
        let v: Value = serde_json::from_str(&d.merge()?)?;
        assert_eq!(
            v,
            json!({"WINDOW_BOUNDS":{"width":951,"height":700},"IS_MAXIMIZED":false,"other":42})
        );
        Ok(())
    }
    #[test]
    fn to_phoenix() -> Result<()> {
        let mut d = Diff::compare(
            StableElectron,
            CanaryPhoenix,
            ELECTRON.into(),
            PHOENIX.into(),
        )?;
        d.rows[4].selected = true;
        let v: Value = serde_json::from_str(&d.merge()?)?;
        let window: Value = serde_json::from_str(v["desktop.window_state"].as_str().unwrap())?;
        assert_eq!(window["display"], "keep");
        assert_eq!(window["maximized"], false);
        assert_eq!(window["width"], 950.5);
        assert_eq!(v["private"], "unchanged");
        assert!(v.get("other").is_none());
        Ok(())
    }
    #[test]
    fn ignores_missing_and_invalid_values() -> Result<()> {
        let mut d = Diff::compare(
            StableElectron,
            CanaryElectron,
            ELECTRON.into(),
            r#"{"WINDOW_BOUNDS":{"width":-1}}"#.into(),
        )?;
        assert!(!d.rows.iter().any(Row::available));
        d.rows[0].selected = true;
        assert!(d.merge().is_err());
        assert!(Profile::parse(CanaryPhoenix, r#"{"desktop.window_state":"broken"}"#).is_err());
        Ok(())
    }
    #[test]
    fn between_electron_profiles() -> Result<()> {
        let mut d = Diff::compare(
            StableElectron,
            CanaryElectron,
            r##"{"BACKGROUND_COLOR":"#FFFF00"}"##.into(),
            r##"{"BACKGROUND_COLOR":"#222222","other":true}"##.into(),
        )?;
        d.rows[6].selected = true;
        let v: Value = serde_json::from_str(&d.merge()?)?;
        assert_eq!(v["BACKGROUND_COLOR"], "#FFFF00");
        assert_eq!(v["other"], true);
        Ok(())
    }
}
