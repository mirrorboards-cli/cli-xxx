//! `xxx wallet transfer|transfer2|sign_memo|read_memo`: transfers and their memos. A memo is
//! sealed and opened by the vault's session; its private memo key never leaves the vault.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::memos::{self, VaultIdentity};
use mirrornet_wallet_xxx_cli::transfers::{self, TransferRequest};
use serde_json::json;

use super::{IdentityArgs, ReadArgs, WalletFormat, WriteArgs};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Send an amount of an asset from one account to another, with a sealed memo or ""
    #[command(
        name = "transfer",
        after_long_help = "Examples:\n  xxx wallet transfer ai-payer ai-payee 0.01 MBT \"\" --identity ai-payer --preview\n  xxx wallet transfer ai-payer ai-payee 0.01 MBT \"for lunch\" --identity ai-payer"
    )]
    Transfer(TransferArgs),

    /// As transfer; with -o json it prints the transaction's id and the transaction
    #[command(
        name = "transfer2",
        after_long_help = "Examples:\n  xxx wallet transfer2 ai-payer ai-payee 0.01 MBT \"\" --identity ai-payer -o json"
    )]
    Transfer2(TransferArgs),

    /// Seal a memo from the identity's memo key to a recipient; sends nothing
    #[command(
        name = "sign_memo",
        after_long_help = "Examples:\n  xxx wallet sign_memo ai-payer ai-payee hello --identity ai-payer -o json"
    )]
    SignMemo(SignMemoArgs),

    /// The text of a memo sent to or by the identity
    #[command(
        name = "read_memo",
        after_long_help = "Examples:\n  xxx wallet read_memo @memo.json --identity ai-payee"
    )]
    ReadMemo(ReadMemoArgs),
}

#[derive(Debug, Args)]
pub struct TransferArgs {
    /// The account that pays: its name or id
    from: String,

    /// The account that receives: its name or id
    to: String,

    /// The amount in whole units of the asset, e.g. 100.5
    amount: String,

    /// The asset's symbol or id, e.g. MBT
    asset_symbol: String,

    /// The memo, sealed for the recipient; "" for none
    memo: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct SignMemoArgs {
    /// The sender: an account (its memo key) or an MBT… key; it must be the identity's memo key
    from: String,

    /// The recipient: an account (its memo key) or an MBT… key
    to: String,

    /// The text of the memo
    memo: String,

    #[command(flatten)]
    sealer: IdentityArgs,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct ReadMemoArgs {
    /// The memo as JSON ({"from", "to", "nonce", "message"}) or @file.json
    memo: String,

    #[command(flatten)]
    reader: IdentityArgs,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::Transfer(arguments) | Self::Transfer2(arguments) => &arguments.write.read,
            Self::SignMemo(arguments) => &arguments.read,
            Self::ReadMemo(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::Transfer(arguments) => {
            let sent = send_transfer(arguments).await?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::Transfer2(arguments) => {
            let sent = send_transfer(arguments).await?;
            let json = arguments.write.read.output.format == WalletFormat::Json;

            match (sent, json) {
                (Some(sent), true) => {
                    let answer = json!([sent.transaction_id, sent.transaction]);
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&answer).map_err(anyhow::Error::from)?
                    );

                    Ok(Outcome::Done)
                }
                (sent, _) => arguments.write.print_sent(sent.as_ref()),
            }
        }
        Command::SignMemo(arguments) => sign_memo(arguments).await,
        Command::ReadMemo(arguments) => read_memo(arguments).await,
    }
}

async fn send_transfer(
    arguments: &TransferArgs,
) -> Result<Option<mirrornet_xxx_cli::write::Sent>, crate::outcome::CommandError> {
    let options = arguments.write.options()?;
    let mut api = arguments.write.read.connect().await?;

    let request = TransferRequest {
        from: &arguments.from,
        to: &arguments.to,
        amount: &arguments.amount,
        asset_symbol: &arguments.asset_symbol,
        memo: &arguments.memo,
    };
    let sessions = arguments.write.signer.sessions();
    let sent = transfers::transfer(&mut api, &options, &request, &sessions)
        .await
        .map_err(session_error)?;

    Ok(sent)
}

async fn sign_memo(arguments: &SignMemoArgs) -> CommandResult {
    let found = arguments.sealer.find()?;
    let who = VaultIdentity {
        vault: &found.vault,
        identity: &found.identity.label,
    };
    let mut api = arguments.read.connect().await?;

    let sessions = arguments.sealer.sessions();
    let memo = memos::sign_memo(
        &mut api,
        &sessions,
        &who,
        &arguments.from,
        &arguments.to,
        &arguments.memo,
    )
    .await
    .map_err(session_error)?;

    arguments.read.output.print(&memo)
}

async fn read_memo(arguments: &ReadMemoArgs) -> CommandResult {
    let found = arguments.reader.find()?;
    let who = VaultIdentity {
        vault: &found.vault,
        identity: &found.identity.label,
    };

    let sessions = arguments.reader.sessions();
    let text = memos::read_memo(&sessions, &who, &arguments.memo)
        .await
        .map_err(session_error)?;

    arguments.read.output.print(&json!(text.as_str()))
}
