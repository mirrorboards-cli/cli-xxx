//! `xxx mirrorboard passphrase add <IDENTITY> [PATH]`: one more identity gets a slot of an
//! instance's passphrase, e.g. a vault only for CI. The identity is the object, not who acts.

use std::path::PathBuf;

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrorboard_xxx_cli::passphrase::add_slot;

use crate::identity::{ActingIdentityArgs, find_acting_identity};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::VaultSecretArgs;
use crate::session::{command_session, end_command_session, session_error};

pub const ADD_EXAMPLES: &str = "Examples:
  xxx mirrorboard passphrase add ci-deployer
  xxx mirrorboard passphrase add ci-deployer ./instance --stack prod";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Give one more identity a slot of the instance's passphrase, e.g. a vault only for CI
    #[command(after_long_help = ADD_EXAMPLES)]
    Add(AddArguments),
}

impl Command {
    pub(super) fn output_format(&self) -> Format {
        match self {
            Self::Add(arguments) => arguments.output.format,
        }
    }
}

#[derive(Debug, Args)]
pub struct AddArguments {
    /// The identity the passphrase is sealed for, by its name
    #[arg(value_name = "IDENTITY")]
    identity: String,

    /// The instance's program directory (Pulumi.yaml); without it, the current directory
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    /// The stack; without it, the only Pulumi.<stack>.yaml there
    #[arg(long, value_name = "NAME")]
    stack: Option<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

#[derive(Debug, serde::Serialize)]
struct Added {
    identity: String,
    vault: String,
    stack: String,
    file: PathBuf,
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::Add(arguments) => add(arguments).await,
    }
}

async fn add(arguments: &AddArguments) -> CommandResult {
    let named = ActingIdentityArgs {
        identity: arguments.identity.clone(),
        vault: arguments.vault.clone(),
    };
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let found = find_acting_identity(&named, &vaults_directory)?;

    let directory = match &arguments.path {
        Some(path) => path.clone(),
        None => std::env::current_dir().context("the current directory is unreadable")?,
    };

    let mut opened_for_command = None;
    let open_session = async || {
        let (client, opened) = command_session(&found.vault, &arguments.secrets)
            .await
            .map_err(|error| anyhow::anyhow!(error.message))?;
        opened_for_command = Some(opened);

        Ok(client)
    };
    let added = add_slot(
        &directory,
        arguments.stack.as_deref(),
        &found.vault,
        &found.identity.label,
        open_session,
    )
    .await;
    if let Some(opened) = opened_for_command {
        end_command_session(opened).await;
    }
    let added = added.map_err(session_error)?;

    let result = Added {
        identity: found.identity.label.clone(),
        vault: found.vault.clone(),
        stack: added.stack,
        file: added.file,
    };
    match arguments.output.format {
        Format::Json => print_json(&result)?,
        Format::Text => println!(
            "{} ({}): a slot of the passphrase of {} ({})",
            result.identity,
            result.vault,
            result.stack,
            result.file.display()
        ),
    }

    Ok(Outcome::Done)
}
