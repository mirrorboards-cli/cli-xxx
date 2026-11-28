//! `xxx stack passphrase add|list|remove`: the XKeys slots of a stack's passphrase, of a platform
//! or of a mirrorboard instance. The identity is the object, not who acts: `add` gives it a slot,
//! sealed in its vault's session, which opens for the command when it is locked; the passphrase
//! itself opens with a slot whose vault's session runs.

use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use xstacks_xxx_cli::slots::{SlotEntry, SlotHolder, SlotKind, add, list, remove};

use super::{find_identity, path_or_here, vault_identity};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json, print_list_line};
use crate::secrets::VaultSecretArgs;
use crate::session::{CommandSessions, session_error};

pub const ADD_EXAMPLES: &str = "Examples:
  xxx stack passphrase add ci-deployer
  xxx stack passphrase add ci-deployer ~/platforms/mirrornet --vault ci";

pub const LIST_EXAMPLES: &str = "Examples:
  xxx stack passphrase list
  xxx stack passphrase list ~/instances/acta-network -o json";

pub const REMOVE_EXAMPLES: &str = "Examples:
  xxx stack passphrase remove ci-deployer
  xxx stack passphrase remove ci-deployer . --vault ci";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Give one more identity a slot of the passphrase, e.g. a vault only for CI
    #[command(after_long_help = ADD_EXAMPLES)]
    Add(AddArguments),

    /// List the slots that open the passphrase
    #[command(after_long_help = LIST_EXAMPLES)]
    List(ListArguments),

    /// Remove an identity's slot of the passphrase; the last slot stays
    #[command(after_long_help = REMOVE_EXAMPLES)]
    Remove(RemoveArguments),
}

impl Command {
    pub(super) fn output_format(&self) -> Format {
        match self {
            Self::Add(arguments) => arguments.output.format,
            Self::List(arguments) => match arguments.format {
                ListFormat::Json => Format::Json,
                ListFormat::Text | ListFormat::Name => Format::Text,
            },
            Self::Remove(arguments) => arguments.output.format,
        }
    }
}

pub(super) fn run(command: &Command) -> CommandResult {
    match command {
        Command::Add(arguments) => run_add(arguments),
        Command::List(arguments) => run_list(arguments),
        Command::Remove(arguments) => run_remove(arguments),
    }
}

/// The help of PATH, the same in every command of the group.
const PATH_HELP: &str = "The directory of a platform (platform.yaml in it or above it) or of a mirrorboard instance (Pulumi.yaml); without it, the current directory";

#[derive(Debug, Args)]
pub struct AddArguments {
    /// The identity the passphrase is sealed for, by its name
    #[arg(value_name = "IDENTITY")]
    identity: String,

    #[arg(value_name = "PATH", help = PATH_HELP)]
    path: Option<PathBuf>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Added {
    identity: String,
    vault: String,
    of: String,
    file: PathBuf,
}

fn run_add(arguments: &AddArguments) -> CommandResult {
    let found = find_identity(&arguments.identity, arguments.vault.as_deref())?;
    let who = vault_identity(&found)?;

    let path = path_or_here(arguments.path.as_deref())?;
    let holder = SlotHolder::of_path(&path)?;

    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };
    let file = add(&holder, &who, &sessions).map_err(session_error)?;

    let added = Added {
        identity: who.identity.clone(),
        vault: who.vault.clone(),
        of: holder.name().to_owned(),
        file,
    };
    match arguments.output.format {
        Format::Json => print_json(&added)?,
        Format::Text => println!(
            "{} ({}): a slot of the passphrase of {} ({})",
            added.identity,
            added.vault,
            added.of,
            added.file.display()
        ),
    }

    Ok(Outcome::Done)
}

/// The formats of a list: text, json, and the slots' names one per line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum ListFormat {
    /// One line per slot
    #[default]
    Text,
    /// One JSON object on standard output
    Json,
    /// The slots' names, one per line
    Name,
}

#[derive(Debug, Args)]
pub struct ListArguments {
    #[arg(value_name = "PATH", help = PATH_HELP)]
    path: Option<PathBuf>,

    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = ListFormat::Text,
        help_heading = "Output"
    )]
    format: ListFormat,
}

#[derive(Debug, Serialize)]
struct SlotList {
    of: String,
    slots: Vec<SlotEntry>,
}

fn run_list(arguments: &ListArguments) -> CommandResult {
    let path = path_or_here(arguments.path.as_deref())?;
    let holder = SlotHolder::of_path(&path)?;
    let slots = list(&holder)?;

    match arguments.format {
        ListFormat::Json => {
            let listed = SlotList {
                of: holder.name().to_owned(),
                slots,
            };

            print_json(&listed)?;
        }
        ListFormat::Name => {
            for slot in &slots {
                println!("{}", slot.qualified_name());
            }
        }
        ListFormat::Text => {
            for slot in &slots {
                print_list_line(&slot_line(slot));
            }
        }
    }

    Ok(Outcome::Done)
}

/// `xkeys     infra/deployer  MBT6…  unlocked here`.
fn slot_line(slot: &SlotEntry) -> String {
    let kind = match slot.kind {
        SlotKind::Xkeys => "xkeys",
        SlotKind::Password => "password",
        SlotKind::Yubikey => "yubikey",
    };

    let mut parts = vec![format!("{kind:<9} {}", slot.name)];
    if let Some(key) = &slot.key {
        parts.push(key.clone());
    }
    if let Some(label) = &slot.label {
        parts.push(label.clone());
    }
    if let Some(running) = slot.session_running {
        let state = match running {
            true => "unlocked here",
            false => "locked",
        };
        parts.push(state.to_owned());
    }

    parts.join("  ")
}

#[derive(Debug, Args)]
pub struct RemoveArguments {
    /// The identity whose slot goes, by its name
    #[arg(value_name = "IDENTITY")]
    identity: String,

    #[arg(value_name = "PATH", help = PATH_HELP)]
    path: Option<PathBuf>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Removed {
    identity: String,
    vault: String,
    of: String,
}

/// The slot is named as the slots name it; its vault need not be on this computer.
fn run_remove(arguments: &RemoveArguments) -> CommandResult {
    let path = path_or_here(arguments.path.as_deref())?;
    let holder = SlotHolder::of_path(&path)?;

    let who = remove(&holder, &arguments.identity, arguments.vault.as_deref())?;

    let removed = Removed {
        identity: who.identity,
        vault: who.vault,
        of: holder.name().to_owned(),
    };
    match arguments.output.format {
        Format::Json => print_json(&removed)?,
        Format::Text => println!(
            "{} ({}): no slot of the passphrase of {} any more",
            removed.identity, removed.vault, removed.of
        ),
    }

    Ok(Outcome::Done)
}
