//! `xxx wallet sign_message|verify_message|verify_signed_message|verify_encapsulated_message`:
//! a message signed with an account's memo key, and whether a message was signed with the memo
//! key of the account that claims it. `sign_message` sends nothing.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::memos::VaultIdentity;
use mirrornet_wallet_xxx_cli::messages::{self, MessageParts};
use serde_json::json;

use super::{IdentityArgs, ReadArgs, WalletFormat};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
// The variants share a prefix or a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// Sign a text with an account's memo key, held by the identity; sends nothing
    #[command(
        name = "sign_message",
        after_long_help = "Examples:\n  xxx wallet sign_message ai-payer \"hello\" --identity ai-payer\n  xxx wallet sign_message ai-payer \"hello\" --identity ai-payer -o json"
    )]
    SignMessage(SignMessageArgs),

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
pub struct SignMessageArgs {
    /// The account that signs: its name or id
    signer: String,

    /// The text to sign
    message: String,

    #[command(flatten)]
    signing: IdentityArgs,

    #[command(flatten)]
    read: ReadArgs,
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
            Self::SignMessage(arguments) => &arguments.read,
            Self::VerifyMessage(arguments) => &arguments.read,
            Self::VerifySignedMessage(arguments) => &arguments.read,
            Self::VerifyEncapsulatedMessage(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::SignMessage(arguments) => sign_message(arguments).await,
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

/// With -o fields the message in its BEGIN/END text form, as cli_wallet prints it; with -o json
/// the signed message as JSON.
async fn sign_message(arguments: &SignMessageArgs) -> CommandResult {
    let found = arguments.signing.find()?;
    let who = VaultIdentity {
        vault: &found.vault,
        identity: &found.identity.label,
    };
    let mut api = arguments.read.connect().await?;

    let sessions = arguments.signing.sessions();
    let signed = messages::sign_message(
        &mut api,
        &sessions,
        &who,
        &arguments.signer,
        &arguments.message,
    )
    .await
    .map_err(session_error)?;

    if arguments.read.output.format == WalletFormat::Json {
        let value = serde_json::to_value(&signed).map_err(anyhow::Error::from)?;

        return arguments.read.output.print(&value);
    }

    println!("{}", signed.encapsulated()?);

    Ok(Outcome::Done)
}
