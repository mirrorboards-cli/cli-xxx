//! `xxx wallet htlc_create|htlc_redeem|htlc_extend`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::htlc_writes;

use super::{WalletFormat, WriteArgs};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
// The variants share a prefix or a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// Lock funds in a hashed time-lock contract for an account
    #[command(
        name = "htlc_create",
        after_long_help = "Examples:\n  xxx wallet htlc_create <SOURCE> <DESTINATION> <AMOUNT> <ASSET> <HASH_ALGORITHM> <PREIMAGE_HASH> <PREIMAGE_SIZE> <CLAIM_PERIOD_SECONDS> <MEMO> --identity <IDENTITY> --preview"
    )]
    HtlcCreate(HtlcCreateArguments),

    /// Take the funds of a contract by presenting the preimage of its hash
    #[command(
        name = "htlc_redeem",
        after_long_help = "Examples:\n  xxx wallet htlc_redeem <HTLC_ID> <ISSUER> <PREIMAGE> --identity <IDENTITY> --preview"
    )]
    HtlcRedeem(HtlcRedeemArguments),

    /// Add seconds to a contract's expiration
    #[command(
        name = "htlc_extend",
        after_long_help = "Examples:\n  xxx wallet htlc_extend <HTLC_ID> <ISSUER> <SECONDS_TO_ADD> --identity <IDENTITY> --preview"
    )]
    HtlcExtend(HtlcExtendArguments),
}

#[derive(Debug, Args)]
pub struct HtlcCreateArguments {
    /// The account that reserves the funds and pays the fee: its name or id
    source: String,

    /// The account that receives the funds when it presents the preimage: its name or id
    destination: String,

    /// The amount in whole units of the asset, e.g. 100.5
    amount: String,

    /// The asset's symbol or id, e.g. MBT
    asset: String,

    /// The algorithm of the hash: RIPEMD160, SHA1, SHA256 or HASH160 (any case)
    hash_algorithm: String,

    /// The hash of the preimage in hex (20 bytes, for SHA256 32 bytes)
    preimage_hash: String,

    /// The size of the preimage in bytes
    preimage_size: u16,

    /// How many seconds after creation until the contract expires and the funds go back
    claim_period_seconds: u32,

    /// The memo, sealed from the source's memo key for the destination; "" for none
    memo: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct HtlcExtendArguments {
    /// The id of the contract, 1.16.N
    htlc_id: String,

    /// The account that extends and pays the fee: its name or id
    issuer: String,

    /// How many seconds to add to the contract's expiration
    seconds_to_add: u32,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct HtlcRedeemArguments {
    /// The id of the contract, 1.16.N
    htlc_id: String,

    /// The account that redeems and pays the fee: its name or id
    issuer: String,

    /// The preimage, as the text it was hashed from
    preimage: String,
    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::HtlcCreate(arguments) => arguments.write.read.output.format,
            Self::HtlcRedeem(arguments) => arguments.write.read.output.format,
            Self::HtlcExtend(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::HtlcCreate(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = htlc_writes::HtlcCreateRequest {
                source: arguments.source.clone(),
                destination: arguments.destination.clone(),
                amount: arguments.amount.clone(),
                asset: arguments.asset.clone(),
                hash_algorithm: arguments.hash_algorithm.clone(),
                preimage_hash: arguments.preimage_hash.clone(),
                preimage_size: arguments.preimage_size,
                claim_period_seconds: arguments.claim_period_seconds,
                memo: arguments.memo.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = htlc_writes::htlc_create(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::HtlcRedeem(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = htlc_writes::HtlcRedeemRequest {
                htlc_id: arguments.htlc_id.clone(),
                issuer: arguments.issuer.clone(),
                preimage: arguments.preimage.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = htlc_writes::htlc_redeem(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::HtlcExtend(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = htlc_writes::HtlcExtendRequest {
                htlc_id: arguments.htlc_id.clone(),
                issuer: arguments.issuer.clone(),
                seconds_to_add: arguments.seconds_to_add,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = htlc_writes::htlc_extend(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
