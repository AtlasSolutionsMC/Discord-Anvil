use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Cannot read {}", path.display())),
    }
}

fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}

// Return the backup path when replacing an existing file.
pub fn replace(path: &Path, original: Option<&str>, new: &str) -> Result<Option<PathBuf>> {
    if original == Some(new) {
        return Ok(None);
    }
    let stem = format!(
        "{}.{}-{}",
        path.file_name()
            .context("Missing filename")?
            .to_string_lossy(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        std::process::id()
    );
    let tmp = path.with_file_name(format!("{stem}.tmp"));
    let backup = path.with_file_name(format!("{stem}.bak"));
    create(&tmp, new.as_bytes()).with_context(|| format!("Cannot stage {}", path.display()))?;
    let result = (|| {
        ensure!(
            read(path)?.as_deref() == original,
            "File changed. Refresh before saving."
        );
        if let Some(previous) = original {
            create(&backup, previous.as_bytes()).context("Could not back up settings")?;
            fs::rename(&tmp, path).with_context(|| format!("Cannot update {}", path.display()))?;
            Ok(Some(backup))
        } else {
            // Create only if another process hasn't created it meanwhile.
            fs::hard_link(&tmp, path)
                .with_context(|| format!("Cannot create {}", path.display()))?;
            Ok(None)
        }
    })();
    if !matches!(result, Ok(Some(_))) {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backups_and_conflicts() -> Result<()> {
        let path = std::env::temp_dir().join(format!(
            "anvil-test-{}-{}.json",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        replace(&path, None, "first")?;
        assert!(replace(&path, Some("stale"), "bad").is_err());
        assert_eq!(read(&path)?.as_deref(), Some("first"));
        let backup = replace(&path, Some("first"), "second")?.unwrap();
        assert_eq!(read(&backup)?.as_deref(), Some("first"));
        assert_eq!(read(&path)?.as_deref(), Some("second"));
        fs::remove_file(backup)?;
        fs::remove_file(path)?;
        Ok(())
    }
}
