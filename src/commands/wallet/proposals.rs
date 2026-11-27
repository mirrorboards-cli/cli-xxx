//! `xxx wallet propose_parameter_change|propose_fee_change|approve_proposal`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::proposals;

use super::{WalletFormat, WriteArgs};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Propose that the committee change chain parameters
    #[command(
        name = "propose_parameter_change",
        after_long_help = "Examples:\n  xxx wallet propose_parameter_change <PROPOSING_ACCOUNT> <EXPIRATION_TIME> <CHANGED_VALUES> --identity <IDENTITY> --preview"
    )]
    ProposeParameterChange(ProposeParameterChangeArguments),

    /// Propose that the committee change the fees of operations
    #[command(
        name = "propose_fee_change",
        after_long_help = "Examples:\n  xxx wallet propose_fee_change <PROPOSING_ACCOUNT> <EXPIRATION_TIME> <CHANGED_VALUES> --identity <IDENTITY> --preview"
    )]
    ProposeFeeChange(ProposeFeeChangeArguments),

    /// Add or take back approvals of a proposal
    #[command(
        name = "approve_proposal",
        after_long_help = "Examples:\n  xxx wallet approve_proposal <FEE_PAYING_ACCOUNT> <PROPOSAL_ID> <DELTA> --identity <IDENTITY> --preview"
    )]
    ApproveProposal(ApproveProposalArguments),
}

#[derive(Debug, Args)]
pub struct ApproveProposalArguments {
    /// The account that pays the fee of this approval: its name or id
    fee_paying_account: String,

    /// The proposal (1.10.N)
    proposal_id: String,

    /// The approvals to add or take back, as JSON or @path.json; every list may be left out:
    /// {"active_approvals_to_add": ["committee-account"], "active_approvals_to_remove": [],
    /// "owner_approvals_to_add": [], "owner_approvals_to_remove": [],
    /// "key_approvals_to_add": ["MBT..."], "key_approvals_to_remove": []}. Accounts by name or id
    delta: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct ProposeFeeChangeArguments {
    /// The account that proposes and pays the fee: its name or id
    proposing_account: String,

    /// When the proposal takes effect if the committee approved it, else expires, UTC:
    /// 2026-12-01T00:00:00
    expiration_time: String,

    /// The fees to change, as a JSON object or @path.json: an operation (its name such as
    /// "transfer", or its number) to its new fee parameters, e.g. {"transfer": {"fee": 100000,
    /// "price_per_kbyte": 100000}}, and "scale" for the schedule's scale. Every other fee stays
    changed_values: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct ProposeParameterChangeArguments {
    /// The account that proposes and pays the fee: its name or id
    proposing_account: String,

    /// When the proposal takes effect if the committee approved it, else expires, UTC:
    /// 2026-12-01T00:00:00
    expiration_time: String,

    /// The chain parameters to change, as a JSON object or @path.json, e.g.
    /// {"block_interval": 5}; every other parameter stays as it is now. `current_fees` is
    /// changed with propose_fee_change
    changed_values: String,
    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::ProposeParameterChange(arguments) => arguments.write.read.output.format,
            Self::ProposeFeeChange(arguments) => arguments.write.read.output.format,
            Self::ApproveProposal(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::ProposeParameterChange(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = proposals::ProposeParameterChangeRequest {
                proposing_account: arguments.proposing_account.clone(),
                expiration_time: arguments.expiration_time.clone(),
                changed_values: arguments.changed_values.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = proposals::propose_parameter_change(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::ProposeFeeChange(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = proposals::ProposeFeeChangeRequest {
                proposing_account: arguments.proposing_account.clone(),
                expiration_time: arguments.expiration_time.clone(),
                changed_values: arguments.changed_values.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = proposals::propose_fee_change(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::ApproveProposal(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = proposals::ApproveProposalRequest {
                fee_paying_account: arguments.fee_paying_account.clone(),
                proposal_id: arguments.proposal_id.clone(),
                delta: arguments.delta.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = proposals::approve_proposal(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
