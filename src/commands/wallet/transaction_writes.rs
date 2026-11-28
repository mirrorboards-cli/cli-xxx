//! `xxx wallet sign_transaction|sign_transaction2|add_transaction_signature|
//! broadcast_transaction`: a transaction given as JSON, signed by the keys of one identity it
//! needs and passed on, or sent. Signing sends nothing unless `--broadcast` says so: cli_wallet's
//! `broadcast` of these methods defaults to false.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::memos::VaultIdentity;
use mirrornet_wallet_xxx_cli::transaction_writes::{self, Preparation, SigningRequest};
use mirrornet_xxx_cli::write::Sent;
use serde_json::json;

use super::{IdentityArgs, ReadArgs, WalletFormat, chain_key};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
// The variants share a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// Sign a transaction with the identity's keys it needs, with a new header; sends nothing
    #[command(
        name = "sign_transaction",
        after_long_help = "Examples:\n  xxx wallet sign_transaction @unsigned.json --identity ai-payer -o json > signed.json\n  xxx wallet sign_transaction @unsigned.json --identity ai-payer --broadcast"
    )]
    SignTransaction(SignArgs),

    /// As sign_transaction, and the identity's keys given with --signing-keys sign too
    #[command(
        name = "sign_transaction2",
        after_long_help = "Examples:\n  xxx wallet sign_transaction2 @unsigned.json --signing-keys MBT6… --identity ai-payer -o json"
    )]
    SignTransaction2(SignWithKeysArgs),

    /// Add the signatures of the identity's keys a transaction still needs; sends nothing
    #[command(
        name = "add_transaction_signature",
        after_long_help = "Examples:\n  xxx wallet add_transaction_signature @signed-by-one.json --identity ai-payee -o json"
    )]
    AddTransactionSignature(SignArgs),

    /// Send a signed transaction and wait until it is in a block
    #[command(
        name = "broadcast_transaction",
        after_long_help = "Examples:\n  xxx wallet broadcast_transaction @signed.json"
    )]
    BroadcastTransaction(BroadcastArgs),
}

#[derive(Debug, Args)]
pub struct SignArgs {
    /// The transaction as JSON, or @path.json; signatures and extensions may be left out
    tx: String,

    /// Also send the signed transaction; without it, it is only signed and printed
    #[arg(long)]
    broadcast: bool,

    #[command(flatten)]
    signer: IdentityArgs,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct SignWithKeysArgs {
    #[command(flatten)]
    signing: SignArgs,

    /// Keys of the identity that must sign besides the ones the transaction needs: MBT…, or
    /// <IDENTITY>[:<ROLE>] (active without a role)
    #[arg(long, num_args = 1.., value_name = "KEY")]
    signing_keys: Vec<String>,
}

#[derive(Debug, Args)]
pub struct BroadcastArgs {
    /// The signed transaction as JSON, or @path.json
    tx: String,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::SignTransaction(arguments) | Self::AddTransactionSignature(arguments) => {
                &arguments.read
            }
            Self::SignTransaction2(arguments) => &arguments.signing.read,
            Self::BroadcastTransaction(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::SignTransaction(arguments) => sign(arguments, &[], Preparation::Renew).await,
        Command::SignTransaction2(arguments) => {
            let mut signing_keys = Vec::new();
            for key in &arguments.signing_keys {
                let secrets = &arguments.signing.signer.secrets;
                signing_keys.push(chain_key(key, "active", secrets).await?);
            }

            sign(&arguments.signing, &signing_keys, Preparation::Renew).await
        }
        Command::AddTransactionSignature(arguments) => {
            sign(arguments, &[], Preparation::KeepSignatures).await
        }
        Command::BroadcastTransaction(arguments) => broadcast(arguments).await,
    }
}

/// Signs the transaction, prints it, and sends it with `--broadcast`.
async fn sign(
    arguments: &SignArgs,
    signing_keys: &[String],
    preparation: Preparation,
) -> CommandResult {
    let found = arguments.signer.find()?;
    let who = VaultIdentity {
        vault: &found.vault,
        identity: &found.identity.label,
    };
    let mut api = arguments.read.connect().await?;

    let request = SigningRequest {
        transaction: &arguments.tx,
        signing_keys,
        preparation,
    };
    let sessions = arguments.signer.sessions();
    let signed = transaction_writes::sign_transaction(&mut api, &who, &request, &sessions)
        .await
        .map_err(session_error)?;

    let signed_json = serde_json::to_value(&signed).map_err(anyhow::Error::from)?;
    arguments.read.output.print(&signed_json)?;

    if !arguments.broadcast {
        eprintln!("nothing sent (add --broadcast to send it)");

        return Ok(Outcome::Done);
    }

    let sent = transaction_writes::broadcast_transaction(&mut api, &signed).await?;
    eprintln!(
        "sent in transaction {}, block {}",
        sent.transaction_id, sent.block
    );

    Ok(Outcome::Done)
}

/// Sends the signed transaction; `-o json` prints `[transaction_id, transaction]`, as cli_wallet
/// returns it.
async fn broadcast(arguments: &BroadcastArgs) -> CommandResult {
    let transaction = transaction_writes::signed_transaction(&arguments.tx)?;
    let mut api = arguments.read.connect().await?;

    let sent: Sent = transaction_writes::broadcast_transaction(&mut api, &transaction).await?;

    print_broadcast(&sent, arguments.read.output.format)
}

fn print_broadcast(sent: &Sent, format: WalletFormat) -> CommandResult {
    match format {
        WalletFormat::Json => {
            let answer = json!([sent.transaction_id, sent.transaction]);
            let text = serde_json::to_string_pretty(&answer).map_err(anyhow::Error::from)?;
            println!("{text}");
        }
        WalletFormat::Fields => println!(
            "sent in transaction {}, block {}",
            sent.transaction_id, sent.block
        ),
    }

    Ok(Outcome::Done)
}
