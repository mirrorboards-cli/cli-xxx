//! `xxx vault sync <VAULT>`: the vault synchronized with its place now, rather than at its
//! session's next round. A locked vault opens for the one synchronization, with the same secret
//! flags as `vault unlock`, and closes after it.
//!
//! `xxx vault update <VAULT> --sync-file <PATH>`: the vault syncs in a file from now on; a change
//! of where it syncs is a change of the vault, while `sync` means only "now".

use std::path::PathBuf;

use clap::Args;
use xkeys_xxx_cli::opening::{OpenRequest, open};
use xkeys_xxx_cli::syncing::{Synced, sync_in_file, sync_now};
use xkeys_xxx_cli::{Vault, VaultHome};

use super::{chosen_vaults, opening_error, vaults};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::VaultSecretArgs;
use crate::terminal;

pub const SYNC_EXAMPLES: &str = "Examples:
  xxx vault sync work
  xxx vault sync ci --recovery-code-file ~/ci.code";

pub const UPDATE_EXAMPLES: &str = "Examples:
  xxx vault update work --sync-file ~/vaults/work.xkeys
  xxx vault update ci --sync-file ./vaults --recovery-code-stdin";

#[derive(Debug, Args)]
pub struct SyncArguments {
    /// The vault
    #[arg(value_name = "VAULT")]
    vault: String,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

#[derive(Debug, Args)]
pub struct UpdateArguments {
    /// The vault
    #[arg(value_name = "VAULT")]
    vault: String,

    /// Sync the vault in this file from now on: <NAME>.xkeys, or a folder for it. A file of the
    /// same vault at the release this computer holds is linked; a vault that synced elsewhere
    /// moves there. The vault must be locked; it opens here once
    #[arg(long, value_name = "PATH")]
    sync_file: PathBuf,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

fn one_vault(vault: &str) -> Result<VaultHome, CommandError> {
    let vaults = vaults()?;
    chosen_vaults(&vaults, &[vault.to_owned()], false)?;

    let home = vaults.named(vault)?;

    Ok(home)
}

pub(super) async fn sync_vault(arguments: &SyncArguments) -> CommandResult {
    let home = one_vault(&arguments.vault)?;
    let given = arguments.secrets.read_given()?;

    let open_locked = |vault: &mut Vault| {
        let request = OpenRequest {
            vault: &home.name,
            with: None,
            given,
            at_terminal: terminal::is_interactive(),
        };

        open(vault, request).map(drop)
    };
    let synced = sync_now(&home, open_locked).await.map_err(opening_error)?;

    show(&synced, arguments.output.format)
}

pub(super) async fn update_vault(arguments: &UpdateArguments) -> CommandResult {
    let home = one_vault(&arguments.vault)?;
    let given = arguments.secrets.read_given()?;

    let open_locked = |vault: &mut Vault| {
        let request = OpenRequest {
            vault: &home.name,
            with: None,
            given,
            at_terminal: terminal::is_interactive(),
        };

        open(vault, request).map(drop)
    };
    let synced = sync_in_file(&home, &arguments.sync_file, open_locked)
        .await
        .map_err(opening_error)?;

    show(&synced, arguments.output.format)
}

fn show(synced: &Synced, format: Format) -> CommandResult {
    match format {
        Format::Json => print_json(synced)?,
        Format::Text => println!("{}: {} ({})", synced.vault, synced.state, synced.place),
    }

    Ok(Outcome::Done)
}
