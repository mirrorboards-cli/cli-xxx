//! `xxx wallet get_account_history|get_relative_account_history|
//! get_account_history_by_operations`: an account's operations.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::history;

use super::{ReadArgs, WalletFormat};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
// The variants share a prefix or a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// The most recent operations of an account, newest first
    #[command(
        name = "get_account_history",
        after_long_help = "Examples:\n  xxx wallet get_account_history ai-payer 10"
    )]
    GetAccountHistory(AccountHistoryArgs),

    /// An account's operations by their sequence numbers, looking back
    #[command(
        name = "get_relative_account_history",
        after_long_help = "Examples:\n  xxx wallet get_relative_account_history ai-payer 1 20 0"
    )]
    GetRelativeAccountHistory(RelativeHistoryArgs),

    /// An account's operations of some types, each with its transaction's id
    #[command(
        name = "get_account_history_by_operations",
        after_long_help = "Examples:\n  xxx wallet get_account_history_by_operations ai-payer \"[0]\" 0 20"
    )]
    GetAccountHistoryByOperations(HistoryByOperationsArgs),
}

#[derive(Debug, Args)]
pub struct AccountHistoryArgs {
    /// The account's name or id
    name: String,

    /// How many operations, from the most recent
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct RelativeHistoryArgs {
    /// The account's name or id
    name: String,

    /// The sequence number of the earliest operation to return
    stop: u32,

    /// How many operations
    limit: u32,

    /// The sequence number to start from, looking back; 0 starts at the latest operation
    start: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct HistoryByOperationsArgs {
    /// The account's name or id
    name: String,

    /// The operation types as a JSON list of numbers (0 = transfer, 1 = limit order create, …),
    /// or @path.json
    operation_types: String,

    /// The sequence number to start from, looking forward; 0 is the first
    start: u32,

    /// How many operations at most
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::GetAccountHistory(arguments) => &arguments.read,
            Self::GetRelativeAccountHistory(arguments) => &arguments.read,
            Self::GetAccountHistoryByOperations(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::GetAccountHistory(arguments) => {
            let network = arguments.read.network_arguments()?;
            let operations =
                history::get_account_history(&network, &arguments.name, arguments.limit).await?;

            arguments.read.output.print(&operations)
        }
        Command::GetRelativeAccountHistory(arguments) => {
            let network = arguments.read.network_arguments()?;
            let mut api = arguments.read.connect().await?;
            let operations = history::get_relative_account_history(
                &mut api,
                &network,
                &arguments.name,
                arguments.stop,
                arguments.limit,
                arguments.start,
            )
            .await?;

            arguments.read.output.print(&operations)
        }
        Command::GetAccountHistoryByOperations(arguments) => {
            let network = arguments.read.network_arguments()?;
            let mut api = arguments.read.connect().await?;
            let operations = history::get_account_history_by_operations(
                &mut api,
                &network,
                &arguments.name,
                &arguments.operation_types,
                arguments.start,
                arguments.limit,
            )
            .await?;

            arguments.read.output.print(&operations)
        }
    }
}
