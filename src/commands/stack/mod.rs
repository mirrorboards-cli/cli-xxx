//! `xxx stack …`: Pulumi platforms, each one cluster with its state backend and one passphrase,
//! and the passphrase slots of stacks. A command's object is a directory: a platform's root
//! (`platform.yaml`), a group (`deploy.yaml`) or a stack (`Pulumi.yaml`). The flows are
//! `xstacks_xxx_cli`, on the engine of xstacks.
//!
//! The passphrase opens with the XKeys slot of `--identity`, whose vault opens for the command
//! when it is locked, or with a slot's password (`--slot-password-stdin|-file`).

mod configure;
mod deploy;
mod destroy;
mod env;
mod init;
mod lock;
mod passphrase;

use std::path::{Path, PathBuf};

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrorboards_xstacks::library::{Platform, Session};
use mirrorboards_xstacks::xkeys_slot::{SecretString, VaultIdentity};
use xstacks_xxx_cli::passphrase::{PassphraseKey, unlock};

use crate::identity::{ActingIdentityArgs, FoundIdentity, acting_line, find_acting_identity};
use crate::outcome::{CommandError, CommandResult, ErrorCode};
use crate::output::Format;
use crate::secrets::{SlotPasswordArgs, VaultSecretArgs, read_secret};
use crate::session::{CommandSessions, session_error};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Prepare a platform on this computer: its passphrase, state backend and kubectl context
    #[command(after_long_help = init::EXAMPLES)]
    Init(init::Arguments),

    /// Deploy a stack, a group or a whole platform, given by its directory
    #[command(after_long_help = deploy::EXAMPLES)]
    Deploy(deploy::Arguments),

    /// Fill in the configuration the stacks need, asking only for what is missing
    #[command(after_long_help = configure::EXAMPLES)]
    Configure(configure::Arguments),

    /// Destroy a stack, a group or a whole platform, the last stack first
    #[command(after_long_help = destroy::EXAMPLES)]
    Destroy(destroy::Arguments),

    /// Print the environment of a group's Pulumi calls, for `eval` in a shell
    #[command(after_long_help = env::EXAMPLES)]
    Env(env::Arguments),

    /// The slots that open a stack's passphrase, of a platform or a mirrorboard instance
    #[command(subcommand, disable_help_subcommand = true)]
    Passphrase(passphrase::Command),

    /// The lock a Pulumi run left on a stack's state
    #[command(subcommand, disable_help_subcommand = true)]
    Lock(lock::Command),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Init(arguments) => arguments.output.format,
            Self::Deploy(arguments) => arguments.output.format,
            Self::Configure(arguments) => arguments.output.format,
            Self::Destroy(arguments) => arguments.output.format,
            Self::Env(arguments) => arguments.output.format,
            Self::Passphrase(command) => command.output_format(),
            Self::Lock(command) => command.output_format(),
        }
    }
}

/// The flows are synchronous, as the engine is; they run their talks with a vault's session
/// themselves, so no runtime is started here.
pub fn run(command: &Command) -> CommandResult {
    match command {
        Command::Init(arguments) => init::run(arguments),
        Command::Deploy(arguments) => deploy::run(arguments),
        Command::Configure(arguments) => configure::run(arguments),
        Command::Destroy(arguments) => destroy::run(arguments),
        Command::Env(arguments) => env::run(arguments),
        Command::Passphrase(command) => passphrase::run(command),
        Command::Lock(command) => lock::run(command),
    }
}

/// What opens a platform's passphrase: an identity's XKeys slot or a slot's password.
#[derive(Debug, Args)]
pub struct PassphraseKeyArgs {
    /// The identity that acts, by its name; xxx finds its vault on this computer
    #[arg(long, value_name = "IDENTITY", help_heading = "Identity")]
    identity: Option<String>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(
        long,
        value_name = "VAULT",
        requires = "identity",
        help_heading = "Identity"
    )]
    vault: Option<String>,

    #[command(flatten)]
    slot_password: SlotPasswordArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

impl PassphraseKeyArgs {
    /// The key the flags give. An identity is found in this computer's vaults and named on
    /// standard error; a slot's password is read now.
    fn key(&self) -> Result<PassphraseKey, CommandError> {
        let slot_password = self.slot_password.source();
        let vault_secrets_given = !self.secrets.given_sources().is_empty();

        match (&self.identity, slot_password) {
            (Some(_), Some(_)) => Err(anyhow::anyhow!(
                "the passphrase opens one way: give --identity or a slot's password, not both"
            )
            .into()),
            (None, Some(_)) if vault_secrets_given => Err(anyhow::anyhow!(
                "a slot's password opens no vault: the secrets of a vault go with --identity"
            )
            .into()),
            (None, Some(source)) => {
                let password = read_secret(&source, "the slot's password")?;
                let password = SecretString::from(password.as_str().to_owned());

                Ok(PassphraseKey::SlotPassword(password))
            }
            (Some(identity), None) => {
                let found = find_identity(identity, self.vault.as_deref())?;
                eprintln!("{}", acting_line(&found, None));

                Ok(PassphraseKey::Identity(vault_identity(&found)?))
            }
            (None, None) => Err(CommandError::new(
                ErrorCode::AnswerNeeded,
                "say what opens the passphrase: --identity <IDENTITY> with an XKeys slot of it, or --slot-password-stdin|--slot-password-file",
            )),
        }
    }

    /// The platform's passphrase opened with the key, and checked.
    fn unlock<'a>(&self, platform: &'a Platform) -> Result<Session<'a>, CommandError> {
        let key = self.key()?;
        let sessions = CommandSessions {
            secrets: &self.secrets,
        };

        unlock(platform, &key, &sessions).map_err(session_error)
    }
}

/// The identity `name` in this computer's vaults, of `vault` when it is given.
fn find_identity(name: &str, vault: Option<&str>) -> Result<FoundIdentity, CommandError> {
    let named = ActingIdentityArgs {
        identity: name.to_owned(),
        vault: vault.map(str::to_owned),
    };
    let vaults_directory = xkeys_session::vaults::default_directory()?;

    find_acting_identity(&named, &vaults_directory)
}

/// The identity as the slots name it, `<vault>/<identity>`.
fn vault_identity(found: &FoundIdentity) -> Result<VaultIdentity, CommandError> {
    let who = VaultIdentity::new(&found.vault, &found.identity.label)?;

    Ok(who)
}

/// `path`, or the current directory without one.
fn path_or_here(path: Option<&Path>) -> Result<PathBuf, CommandError> {
    match path {
        Some(path) => Ok(path.to_owned()),
        None => {
            let here = std::env::current_dir().context("the current directory is unreadable")?;

            Ok(here)
        }
    }
}
