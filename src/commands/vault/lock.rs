//! `xxx vault lock`: a vault's session locked now, whichever program opened it.

use clap::Args;
use serde::Serialize;
use xkeys_xxx_cli::lock::{Locked, lock};

use super::{chosen_vaults, vaults};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};

pub const LOCK_EXAMPLES: &str = "Examples:
  xxx vault lock work
  xxx vault lock --all";

#[derive(Debug, Args)]
pub struct LockArguments {
    /// The vaults to lock
    #[arg(value_name = "VAULT", required_unless_present = "all")]
    vaults: Vec<String>,

    /// Every vault on this computer
    #[arg(long, conflicts_with = "vaults")]
    all: bool,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct LockedVaults {
    vaults: Vec<Locked>,
}

pub(super) async fn lock_vaults(arguments: &LockArguments) -> CommandResult {
    let vaults = vaults()?;
    let names = chosen_vaults(&vaults, &arguments.vaults, arguments.all)?;

    let mut locked = Vec::new();
    for name in names {
        let one = lock(&name).await?;
        locked.push(one);
    }

    match arguments.output.format {
        Format::Json => print_json(&LockedVaults { vaults: locked })?,
        Format::Text => {
            for vault in &locked {
                let line = match vault.was_unlocked {
                    true => format!("{}: locked", vault.vault),
                    false => format!("{}: locked already", vault.vault),
                };
                println!("{line}");
            }
        }
    }

    Ok(Outcome::Done)
}
