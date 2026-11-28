//! `xxx wallet register_account|upgrade_account`. A key is MBT… or `<IDENTITY>[:<ROLE>]`, the
//! identity found in this computer's vaults; without a role it is the role of the argument.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::account_writes::{self, RegisterAccountRequest};

use super::{WalletFormat, WriteArgs};
use crate::identity::{ActingIdentityArgs, find_acting_identity};
use crate::outcome::{CommandError, CommandResult};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Register a new account with the given owner and active keys
    #[command(
        name = "register_account",
        after_long_help = "Examples:\n  xxx wallet register_account ai-new ai-new ai-new ai-registrar ai-registrar 0 --identity ai-registrar --preview"
    )]
    RegisterAccount(RegisterAccountArgs),

    /// Make an account a lifetime member
    #[command(
        name = "upgrade_account",
        after_long_help = "Examples:\n  xxx wallet upgrade_account ai-payer --identity ai-payer --preview"
    )]
    UpgradeAccount(UpgradeAccountArgs),
}

#[derive(Debug, Args)]
pub struct RegisterAccountArgs {
    /// The new account's name
    name: String,

    /// The owner key: MBT… or <IDENTITY>[:<ROLE>]
    owner: String,

    /// The active key: MBT… or <IDENTITY>[:<ROLE>]; an identity also gives the account its memo
    /// key
    active: String,

    /// The account that pays for the registration and must be a lifetime member
    registrar_account: String,

    /// The account that earns the referrer's share of the fees
    referrer_account: String,

    /// The referrer's share of the registration fee in percent, 0 to 100
    referrer_percent: u32,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpgradeAccountArgs {
    /// The account to make a lifetime member: its name or id
    name: String,

    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::RegisterAccount(arguments) => arguments.write.read.output.format,
            Self::UpgradeAccount(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::RegisterAccount(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = RegisterAccountRequest {
                name: arguments.name.clone(),
                owner: key_in_a_vault(&arguments.owner)?,
                active: key_in_a_vault(&arguments.active)?,
                registrar: arguments.registrar_account.clone(),
                referrer: arguments.referrer_account.clone(),
                referrer_percent: arguments.referrer_percent,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = account_writes::register_account(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpgradeAccount(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let sessions = arguments.write.signer.sessions();
            let sent =
                account_writes::upgrade_account(&mut api, &options, &arguments.name, &sessions)
                    .await
                    .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}

/// A key as the crate takes it: MBT… as it is, `<IDENTITY>[:<ROLE>]` as
/// `<VAULT>/<IDENTITY>[:<ROLE>]`, the vault found in this computer's vaults.
fn key_in_a_vault(argument: &str) -> Result<String, CommandError> {
    let is_a_chain_key = xkeys_chain::keys::public_key_from_string(argument).is_ok();
    if is_a_chain_key {
        return Ok(argument.to_owned());
    }

    let (identity, role) = match argument.split_once(':') {
        Some((identity, role)) => (identity, Some(role)),
        None => (argument, None),
    };

    let named = ActingIdentityArgs {
        identity: identity.to_owned(),
        vault: None,
    };
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let found = find_acting_identity(&named, &vaults_directory)?;

    let in_its_vault = format!("{}/{}", found.vault, found.identity.label);
    match role {
        Some(role) => Ok(format!("{in_its_vault}:{role}")),
        None => Ok(in_its_vault),
    }
}
