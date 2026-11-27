//! `xxx vault …`: the vaults of this computer, where identities' keys are kept. The flows are
//! those of xkeys (`xkeys_xxx_cli`); these modules read the flags, ask only through the shared
//! layer and show the results, one module per command.

mod create;
mod delete;
mod guard;
mod import;
mod list;
mod lock;
mod sync;
mod unlock;

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use clap::Subcommand;
use xkeys_xxx_cli::Vaults;
use xkeys_xxx_cli::guards::Guard;
use xkeys_xxx_cli::opening::AnswerNeeded;

use crate::outcome::{CommandError, CommandResult, ErrorCode};
use crate::output::Format;

use self::create::{CREATE_EXAMPLES, CreateArguments, create_vault};
use self::delete::{DELETE_EXAMPLES, DeleteArguments, delete_vault};
use self::import::{IMPORT_EXAMPLES, ImportArguments, import_vault};
use self::list::{LIST_EXAMPLES, ListArguments, ListFormat, list};
use self::lock::{LOCK_EXAMPLES, LockArguments, lock_vaults};
use self::sync::{
    SYNC_EXAMPLES, SyncArguments, UPDATE_EXAMPLES, UpdateArguments, sync_vault, update_vault,
};
use self::unlock::{UNLOCK_EXAMPLES, UnlockArguments, unlock};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a vault for your identities' keys
    #[command(after_long_help = CREATE_EXAMPLES)]
    Create(CreateArguments),

    /// The vaults on this computer: their guards, where they sync, their identities
    #[command(after_long_help = LIST_EXAMPLES)]
    List(ListArguments),

    /// Open vaults and keep them open for this user's programs until they lock
    #[command(after_long_help = UNLOCK_EXAMPLES)]
    Unlock(UnlockArguments),

    /// Bring a vault onto this computer from its .xkeys file: a backup, or the file it syncs in
    #[command(after_long_help = IMPORT_EXAMPLES)]
    Import(ImportArguments),

    /// Synchronize a vault with its place now: an xkeys server or a file
    #[command(after_long_help = SYNC_EXAMPLES)]
    Sync(SyncArguments),

    /// Change a vault: make it sync in a file from now on
    #[command(after_long_help = UPDATE_EXAMPLES)]
    Update(UpdateArguments),

    /// Delete a vault from this computer; its synced copies stay where they are
    #[command(after_long_help = DELETE_EXAMPLES)]
    Delete(DeleteArguments),

    /// What opens a vault: list, add and remove its guards
    #[command(subcommand, disable_help_subcommand = true)]
    Guard(guard::Command),

    /// Lock vaults now, whichever program opened them
    #[command(after_long_help = LOCK_EXAMPLES)]
    Lock(LockArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Create(arguments) => arguments.output.format,
            Self::List(arguments) => match arguments.format {
                ListFormat::Json => Format::Json,
                ListFormat::Text | ListFormat::Name | ListFormat::Table => Format::Text,
            },
            Self::Unlock(arguments) => arguments.output.format,
            Self::Import(arguments) => arguments.output.format,
            Self::Sync(arguments) => arguments.output.format,
            Self::Update(arguments) => arguments.output.format,
            Self::Delete(arguments) => arguments.output.format,
            Self::Guard(command) => command.output_format(),
            Self::Lock(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Create(arguments) => runtime.block_on(create_vault(arguments)),
        Command::List(arguments) => runtime.block_on(list(arguments)),
        Command::Unlock(arguments) => runtime.block_on(unlock(arguments)),
        Command::Import(arguments) => runtime.block_on(import_vault(arguments)),
        Command::Sync(arguments) => runtime.block_on(sync_vault(arguments)),
        Command::Update(arguments) => runtime.block_on(update_vault(arguments)),
        Command::Delete(arguments) => runtime.block_on(delete_vault(arguments)),
        Command::Guard(command) => runtime.block_on(guard::run(command)),
        Command::Lock(arguments) => runtime.block_on(lock_vaults(arguments)),
    }
}

pub(super) fn vaults() -> Result<Vaults, CommandError> {
    let vaults = Vaults::default_location()?;

    Ok(vaults)
}

/// The vaults named, each of which must be on this computer, or with `--all` every vault here.
pub(super) fn chosen_vaults(
    vaults: &Vaults,
    names: &[String],
    all: bool,
) -> Result<Vec<String>, CommandError> {
    let mut here = vaults.names()?;
    here.sort();

    if all {
        return Ok(here);
    }

    for name in names {
        if !here.contains(name) {
            return Err(CommandError::new(
                ErrorCode::VaultNotFound,
                format!("there is no vault {name} on this computer"),
            ));
        }
    }

    Ok(names.to_vec())
}

pub(super) fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

/// `3h12m`, `40m`, or `now` for a moment that has passed.
pub(super) fn time_until(moment: u64, now: u64) -> String {
    let minutes = moment.saturating_sub(now).div_ceil(60);

    match (minutes / 60, minutes % 60) {
        (0, 0) => "now".to_owned(),
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes}m"),
    }
}

pub(super) fn guards_text(guards: &[Guard]) -> String {
    let names: Vec<&str> = guards.iter().map(|guard| guard.name()).collect();

    match names.is_empty() {
        true => "-".to_owned(),
        false => names.join(", "),
    }
}

/// A secret no flag gave and no terminal can ask is `answer_needed`.
pub fn opening_error(error: anyhow::Error) -> CommandError {
    if let Some(needed) = error.downcast_ref::<AnswerNeeded>() {
        return CommandError::new(ErrorCode::AnswerNeeded, needed.message.clone());
    }

    CommandError::from(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_until_a_moment_is_rounded_up_to_a_minute() {
        assert_eq!(time_until(1_000, 1_000), "now");
        assert_eq!(time_until(1_001, 1_000), "1m");
        assert_eq!(time_until(1_000 + 3 * 3600 + 12 * 60, 1_000), "3h12m");
        assert_eq!(time_until(1_000 + 2 * 3600, 1_000), "2h");
    }
}
