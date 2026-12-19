mod gui;

use anvil::{
    discovery::{self, Kind},
    launch,
    patch::{Diff, Field, Row},
    state::{self, Distribution},
};
use anyhow::{ensure, Result};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "anvil",
    version,
    about = "Discord client launcher and settings manager"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Open the launcher GUI
    Gui,
    /// List installed versions
    Scan,
    /// Show installs and the Canary default
    Status,
    /// Change the Canary default with a backup
    Switch { distribution: Distribution },
    /// Launch the newest build of a client
    Run {
        #[arg(long,default_value="canary",value_parser=["stable","canary","electron","canary-electron","phoenix"])]
        client: String,
    },
    /// Compare supported JSON settings
    PrefsDiff {
        #[arg(long, default_value = "phoenix")]
        from: Kind,
        #[arg(long, default_value = "electron")]
        to: Kind,
    },
    /// Preview selected changes. Close Discord before using --apply.
    PrefsImport {
        #[arg(long)]
        from: Kind,
        #[arg(long)]
        to: Kind,
        #[arg(long = "key", value_delimiter = ',', required = true)]
        keys: Vec<Field>,
        #[arg(long)]
        apply: bool,
    },
}

fn print_diff(diff: &Diff) {
    println!("{:<24} {:<20} Destination", "Setting", "Source");
    for row in &diff.rows {
        println!(
            "{} {:<22} {:<20} {}",
            if row.selected { "*" } else { " " },
            row.field.name(),
            Row::display(&row.source),
            Row::display(&row.target)
        );
    }
    println!("— = missing or unsupported value");
}

fn main() -> Result<()> {
    if std::env::args_os().len() == 1 {
        return anvil::boot::run();
    }
    let command = Cli::parse().command;
    match command {
        Commands::Gui => {
            return gui::run().map_err(|e| anyhow::anyhow!("GUI error: {e}"));
        }
        Commands::Scan | Commands::Status => {
            let inventory = discovery::scan()?;
            for warning in &inventory.warnings {
                eprintln!("Warning: {warning}");
            }
            for install in &inventory.installs {
                println!("{install}");
            }
            if inventory.installs.is_empty() && inventory.warnings.is_empty() {
                println!("No clients detected. Install Discord or Discord Canary and scan again.");
            }
            if matches!(command, Commands::Status) {
                println!("Canary default: {}", state::active_distribution()?.name());
            }
            ensure!(
                !inventory.installs.is_empty() || inventory.warnings.is_empty(),
                "Cannot scan Discord installations"
            );
        }
        Commands::Switch { distribution } => {
            let backup = state::set_distribution(distribution)?;
            println!("Canary default: {}", distribution.name());
            if let Some(file) = backup {
                println!("Backup: {}", file.display());
            }
        }
        Commands::Run { client } => {
            let kind = match client.as_str() {
                "stable" => Kind::StableElectron,
                "electron" | "canary-electron" => Kind::CanaryElectron,
                "phoenix" => Kind::CanaryPhoenix,
                _ => state::active_distribution()?.kind(),
            };
            let inventory = discovery::scan()?;
            let install = state::resolve(&inventory, kind)?;
            if kind == Kind::CanaryPhoenix {
                launch::run_gated(&install)?;
            } else {
                launch::run(&install)?;
            }
        }
        Commands::PrefsDiff { from, to } => print_diff(&Diff::read(from, to)?),
        Commands::PrefsImport {
            from,
            to,
            keys,
            apply,
        } => {
            let mut diff = Diff::read(from, to)?;
            for key in keys {
                let row = diff
                    .rows
                    .iter_mut()
                    .find(|r| r.field == key && r.available())
                    .ok_or_else(|| anyhow::anyhow!("{} is unchanged or unavailable", key.name()))?;
                row.selected = true;
            }
            print_diff(&diff);
            if apply {
                println!("Backup: {}", diff.apply()?.display());
            } else {
                println!("Preview only. Close Discord and repeat with --apply to save.");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsupported_switch() {
        assert!(Cli::try_parse_from(["anvil", "switch", "stable"]).is_err());
        assert!(Cli::try_parse_from(["anvil", "switch", "phoenix"]).is_ok());
    }
    #[test]
    fn import_defaults_to_preview() {
        let cli = Cli::try_parse_from([
            "anvil",
            "prefs-import",
            "--from",
            "stable",
            "--to",
            "phoenix",
            "--key",
            "width,height",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Commands::PrefsImport { apply: false, .. }
        ));
    }
}
