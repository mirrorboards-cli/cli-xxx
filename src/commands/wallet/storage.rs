//! `xxx wallet account_store_map`: entries of an account's map, stored or removed with the
//! node's custom_operations plugin; `get_account_storage` reads them back.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::storage::{self, AccountStoreMapRequest};

use super::{WalletFormat, WriteArgs};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Store or remove entries of an account's map
    #[command(
        name = "account_store_map",
        after_long_help = "Examples:\n  xxx wallet account_store_map ai-payer settings false '{\"theme\": \"dark\"}' --identity ai-payer\n  xxx wallet account_store_map ai-payer settings true '{\"theme\": null}' --identity ai-payer"
    )]
    AccountStoreMap(AccountStoreMapArgs),
}

#[derive(Debug, Args)]
pub struct AccountStoreMapArgs {
    /// The account whose map is changed: its name or id
    account: String,

    /// The catalog (the map's name), 1 to 200 bytes
    catalog: String,

    /// true removes the given keys from the catalog, false stores their values
    #[arg(action = clap::ArgAction::Set)]
    is_to_remove: bool,

    /// A JSON object of keys to values (text, or null), inline or @path.json; with true only the
    /// keys matter
    key_values: String,

    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::AccountStoreMap(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::AccountStoreMap(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = AccountStoreMapRequest {
                account: &arguments.account,
                catalog: &arguments.catalog,
                is_to_remove: arguments.is_to_remove,
                key_values: &arguments.key_values,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = storage::account_store_map(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
