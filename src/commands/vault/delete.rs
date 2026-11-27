//! `xxx vault delete <VAULT> [--yes]`: a vault deleted from this computer, after the person
//! types its name or `--yes` confirms. Its synced copies stay where they are.

use clap::Args;
use serde::Serialize;
use xkeys_xxx_cli::delete::{consequence, delete};

use super::{chosen_vaults, vaults};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::terminal::{YesArgs, confirm_by_typing};

pub const DELETE_EXAMPLES: &str = "Examples:
  xxx vault delete old-work
  xxx vault delete ci --yes";

#[derive(Debug, Args)]
pub struct DeleteArguments {
    /// The vault
    #[arg(value_name = "VAULT")]
    vault: String,

    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Deleted {
    vault: String,
    /// The vault existed nowhere else, or changes not sent to its place went with it.
    lost_something: bool,
}

pub(super) async fn delete_vault(arguments: &DeleteArguments) -> CommandResult {
    let vaults = vaults()?;
    chosen_vaults(&vaults, std::slice::from_ref(&arguments.vault), false)?;
    let home = vaults.named(&arguments.vault)?;

    let consequence = consequence(&home)?;
    confirm_by_typing(&consequence.text, &home.name, &arguments.yes)?;

    delete(&home).await?;

    let deleted = Deleted {
        vault: home.name.clone(),
        lost_something: consequence.loses_something,
    };
    match arguments.output.format {
        Format::Json => print_json(&deleted)?,
        Format::Text => println!("{}: deleted from this computer", deleted.vault),
    }

    Ok(Outcome::Done)
}
