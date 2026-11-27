//! `xxx wallet verify_message|verify_signed_message|verify_encapsulated_message`: whether a
//! message was signed with the memo key of the account that claims it.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::messages::{self, MessageParts};
use serde_json::json;

use super::{ReadArgs, WalletFormat};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Whether a message, given in its parts, was signed by the account's memo key
    #[command(
        name = "verify_message",
        after_long_help = "Examples:\n  xxx wallet verify_message hello ai-payer 600 2026-11-25T15:01:35Z 1f22…"
    )]
    VerifyMessage(VerifyMessageArgs),

    /// Whether a signed message, given as JSON, was signed by the account's memo key
    #[command(
        name = "verify_signed_message",
        after_long_help = "Examples:\n  xxx wallet verify_signed_message @signed-message.json"
    )]
    VerifySignedMessage(SignedMessageArgs),

    /// Whether a message in its BEGIN/END text form was signed by the account's memo key
    #[command(
        name = "verify_encapsulated_message",
        after_long_help = "Examples:\n  xxx wallet verify_encapsulated_message @message.txt"
    )]
    VerifyEncapsulatedMessage(EncapsulatedMessageArgs),
}

#[derive(Debug, Args)]
pub struct VerifyMessageArgs {
    /// The text of the message
    message: String,

    /// The name or id of the account that signed it
    account: String,

    /// The block number the message names
    block: u32,

    /// The time the message names, as it was signed (e.g. 2026-11-25T15:01:35Z)
    msg_time: String,

    /// The signature: 65 bytes in hex
    sig: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct SignedMessageArgs {
    /// The signed message as JSON, {"message", "meta": {"account", "memo_key", "block", "time"},
    /// "signature"}, or @path.json
    message: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct EncapsulatedMessageArgs {
    /// The whole message from its BEGIN line to its END line, or @path
    message: String,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::VerifyMessage(arguments) => &arguments.read,
            Self::VerifySignedMessage(arguments) => &arguments.read,
            Self::VerifyEncapsulatedMessage(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::VerifyMessage(arguments) => {
            let mut api = arguments.read.connect().await?;
            let parts = MessageParts {
                message: &arguments.message,
                account: &arguments.account,
                block: arguments.block,
                msg_time: &arguments.msg_time,
                sig: &arguments.sig,
            };
            let is_valid = messages::verify_message(&mut api, &parts).await?;

            arguments.read.output.print(&json!(is_valid))
        }
        Command::VerifySignedMessage(arguments) => {
            let mut api = arguments.read.connect().await?;
            let is_valid = messages::verify_signed_message(&mut api, &arguments.message).await?;

            arguments.read.output.print(&json!(is_valid))
        }
        Command::VerifyEncapsulatedMessage(arguments) => {
            let mut api = arguments.read.connect().await?;
            let is_valid =
                messages::verify_encapsulated_message(&mut api, &arguments.message).await?;

            arguments.read.output.print(&json!(is_valid))
        }
    }
}
