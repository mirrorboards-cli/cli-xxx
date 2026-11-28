//! `xxx wallet create_witness|update_witness|create_committee_member|withdraw_vesting|create_worker|update_worker_votes`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::witness_writes;

use super::{WalletFormat, WriteArgs, chain_key};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make an account a witness; its block signing key is given with --block-signing-key
    #[command(
        name = "create_witness",
        after_long_help = "Examples:\n  xxx wallet create_witness ai-payer https://example.invalid --identity ai-payer --preview"
    )]
    CreateWitness(CreateWitnessArguments),

    /// Change a witness's web page and/or block signing key ("" keeps the current one)
    #[command(
        name = "update_witness",
        after_long_help = "Examples:\n  xxx wallet update_witness ai-payer https://example.invalid ai-payer --identity ai-payer --preview"
    )]
    UpdateWitness(UpdateWitnessArguments),

    /// Make an account a committee member
    #[command(
        name = "create_committee_member",
        after_long_help = "Examples:\n  xxx wallet create_committee_member ai-payer https://example.invalid --identity ai-payer --preview"
    )]
    CreateCommitteeMember(CreateCommitteeMemberArguments),

    /// Withdraw an amount from a witness's pay (or from any vesting balance by its id)
    #[command(
        name = "withdraw_vesting",
        after_long_help = "Examples:\n  xxx wallet withdraw_vesting ai-payer 0.01 XXTEST --identity ai-payer --preview"
    )]
    WithdrawVesting(WithdrawVestingArguments),

    /// Create a worker: a paid project the account votes holders can fund
    #[command(
        name = "create_worker",
        after_long_help = "Examples:\n  xxx wallet create_worker ai-payer 2026-12-01T00:00:00 2026-12-31T00:00:00 1 xxx-trial https://example.invalid @worker.json --identity ai-payer --preview"
    )]
    CreateWorker(CreateWorkerArguments),

    /// Vote for, against or abstain from workers
    #[command(
        name = "update_worker_votes",
        after_long_help = "Examples:\n  xxx wallet update_worker_votes ai-payer @delta.json --identity ai-payer --preview"
    )]
    UpdateWorkerVotes(UpdateWorkerVotesArguments),
}

#[derive(Debug, Args)]
pub struct CreateCommitteeMemberArguments {
    /// The account that becomes a committee member and signs for it: its name or id
    owner_account: String,

    /// The committee member's web page
    url: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct CreateWitnessArguments {
    /// The account that becomes a witness and signs for it: its name or id
    owner_account: String,

    /// The witness's web page
    url: String,

    /// The key the witness node signs blocks with: MBT…, or <IDENTITY>[:<ROLE>] (active without a
    /// role). cli_wallet derives it from its wallet; here it is given, because block keys usually
    /// live on the witness node
    #[arg(long, value_name = "KEY")]
    block_signing_key: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct CreateWorkerArguments {
    /// The account that owns the worker and is paid: its name or id
    owner_account: String,

    /// When the work begins, UTC: 2026-12-01T00:00:00
    work_begin_date: String,

    /// When the work ends, UTC: 2026-12-01T00:00:00
    work_end_date: String,

    /// The pay per day (not per maintenance interval) in the core asset's smallest units, as
    /// cli_wallet takes it
    daily_pay: i64,

    /// Any text
    name: String,

    /// Any text
    url: String,

    /// What becomes of the pay, as JSON or @path.json: {"type": "burn"}, {"type": "refund"} or
    /// {"type": "vesting", "pay_vesting_period_days": 30}
    worker_settings: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateWitnessArguments {
    /// The witness: its owner account (name or id) or its own id (1.6.N)
    witness: String,

    /// The new web page; "" keeps the current one
    url: String,

    /// The new block signing key: MBT…, or <IDENTITY>[:<ROLE>]; "" keeps the current one
    block_signing_key: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateWorkerVotesArguments {
    /// The account that votes and pays the fee: its name or id
    account: String,

    /// The workers to vote for, against or abstain from, as JSON or @path.json:
    /// {"vote_for": ["1.14.1"], "vote_against": [], "vote_abstain": []}; a list may be left out
    delta: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct WithdrawVestingArguments {
    /// The witness whose pay is withdrawn (its owner account or its id 1.6.N), or the id of a
    /// vesting balance (1.13.N)
    witness: String,

    /// The amount in whole units of the asset, e.g. 100.5
    amount: String,

    /// The asset's symbol or id, e.g. MBT
    asset: String,
    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::CreateWitness(arguments) => arguments.write.read.output.format,
            Self::UpdateWitness(arguments) => arguments.write.read.output.format,
            Self::CreateCommitteeMember(arguments) => arguments.write.read.output.format,
            Self::WithdrawVesting(arguments) => arguments.write.read.output.format,
            Self::CreateWorker(arguments) => arguments.write.read.output.format,
            Self::UpdateWorkerVotes(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::CreateWitness(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let secrets = &arguments.write.signer.secrets;
            let block_signing_key =
                chain_key(&arguments.block_signing_key, "active", secrets).await?;

            let request = witness_writes::CreateWitnessRequest {
                owner_account: arguments.owner_account.clone(),
                url: arguments.url.clone(),
                block_signing_key,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = witness_writes::create_witness(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpdateWitness(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            // "" keeps the witness's current key, so it names no identity.
            let keeps_the_key = arguments.block_signing_key.is_empty();
            let block_signing_key = match keeps_the_key {
                true => String::new(),
                false => {
                    let secrets = &arguments.write.signer.secrets;

                    chain_key(&arguments.block_signing_key, "active", secrets).await?
                }
            };

            let request = witness_writes::UpdateWitnessRequest {
                witness: arguments.witness.clone(),
                url: arguments.url.clone(),
                block_signing_key,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = witness_writes::update_witness(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::CreateCommitteeMember(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = witness_writes::CreateCommitteeMemberRequest {
                owner_account: arguments.owner_account.clone(),
                url: arguments.url.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent =
                witness_writes::create_committee_member(&mut api, &options, &request, &sessions)
                    .await
                    .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::WithdrawVesting(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = witness_writes::WithdrawVestingRequest {
                witness: arguments.witness.clone(),
                amount: arguments.amount.clone(),
                asset: arguments.asset.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = witness_writes::withdraw_vesting(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::CreateWorker(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = witness_writes::CreateWorkerRequest {
                owner_account: arguments.owner_account.clone(),
                work_begin_date: arguments.work_begin_date.clone(),
                work_end_date: arguments.work_end_date.clone(),
                daily_pay: arguments.daily_pay,
                name: arguments.name.clone(),
                url: arguments.url.clone(),
                worker_settings: arguments.worker_settings.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = witness_writes::create_worker(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpdateWorkerVotes(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = witness_writes::UpdateWorkerVotesRequest {
                account: arguments.account.clone(),
                delta: arguments.delta.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = witness_writes::update_worker_votes(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
