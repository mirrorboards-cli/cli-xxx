//! `xxx wallet get_transaction_id|serialize_transaction|get_transaction_signers`: a signed
//! transaction given as JSON. The first two are computed from the transaction alone and ask no
//! node.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::transactions;

use super::{ReadArgs, WalletFormat, WalletOutputArgs};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The id of a signed transaction, the same on every network
    #[command(
        name = "get_transaction_id",
        after_long_help = "Examples:\n  xxx wallet get_transaction_id @signed.json"
    )]
    GetTransactionId(LocalTransactionArgs),

    /// The binary form of a signed transaction, in hex
    #[command(
        name = "serialize_transaction",
        after_long_help = "Examples:\n  xxx wallet serialize_transaction @signed.json"
    )]
    SerializeTransaction(LocalTransactionArgs),

    /// The public keys that signed a transaction, on the network's chain
    #[command(
        name = "get_transaction_signers",
        after_long_help = "Examples:\n  xxx wallet get_transaction_signers @signed.json"
    )]
    GetTransactionSigners(SignersArgs),
}

#[derive(Debug, Args)]
pub struct LocalTransactionArgs {
    /// The signed transaction as JSON, or @path.json to read it from a file
    tx: String,

    #[command(flatten)]
    output: WalletOutputArgs,
}

#[derive(Debug, Args)]
pub struct SignersArgs {
    /// The signed transaction as JSON, or @path.json to read it from a file
    tx: String,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::GetTransactionId(arguments) | Self::SerializeTransaction(arguments) => {
                arguments.output.format
            }
            Self::GetTransactionSigners(arguments) => arguments.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::GetTransactionId(arguments) => {
            let id = transactions::get_transaction_id(&arguments.tx)?;

            arguments.output.print(&id)
        }
        Command::SerializeTransaction(arguments) => {
            let bytes = transactions::serialize_transaction(&arguments.tx)?;

            arguments.output.print(&bytes)
        }
        Command::GetTransactionSigners(arguments) => {
            let api = arguments.read.connect().await?;
            let signers = transactions::get_transaction_signers(&api, &arguments.tx)?;

            arguments.read.output.print(&signers)
        }
    }
}
