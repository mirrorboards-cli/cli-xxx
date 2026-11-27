//! `xxx wallet vote_for_witness|vote_for_committee_member|set_voting_proxy|set_desired_witness_and_committee_member_count`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::votes;

use super::{WalletFormat, WriteArgs};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add or take back an account's vote for a witness
    #[command(
        name = "vote_for_witness",
        after_long_help = "Examples:\n  xxx wallet vote_for_witness <VOTING_ACCOUNT> <WITNESS> <APPROVE> --identity <IDENTITY> --preview"
    )]
    VoteForWitness(VoteForWitnessArguments),

    /// Add or take back an account's vote for a committee member
    #[command(
        name = "vote_for_committee_member",
        after_long_help = "Examples:\n  xxx wallet vote_for_committee_member <VOTING_ACCOUNT> <COMMITTEE_MEMBER> <APPROVE> --identity <IDENTITY> --preview"
    )]
    VoteForCommitteeMember(VoteForCommitteeMemberArguments),

    /// Let another account vote for an account, or with no --voting-account vote for itself
    #[command(
        name = "set_voting_proxy",
        after_long_help = "Examples:\n  xxx wallet set_voting_proxy <ACCOUNT> --identity <IDENTITY> --preview"
    )]
    SetVotingProxy(SetVotingProxyArguments),

    /// Set how many witnesses and committee members an account wants the chain to have
    #[command(
        name = "set_desired_witness_and_committee_member_count",
        after_long_help = "Examples:\n  xxx wallet set_desired_witness_and_committee_member_count <ACCOUNT> <WITNESSES> <COMMITTEE_MEMBERS> --identity <IDENTITY> --preview"
    )]
    SetDesiredWitnessAndCommitteeMemberCount(SetDesiredCountsArguments),
}

#[derive(Debug, Args)]
pub struct SetDesiredCountsArguments {
    /// The account whose wish changes: its name or id
    account: String,

    /// How many witnesses the account wants the chain to have
    witnesses: u16,

    /// How many committee members the account wants the chain to have
    committee_members: u16,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct SetVotingProxyArguments {
    /// The account whose votes are handed over: its name or id
    account: String,

    /// The account that votes for it (its name or id); omitted, the account votes for itself
    #[arg(long, value_name = "ACCOUNT")]
    voting_account: Option<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct VoteForCommitteeMemberArguments {
    /// The account that votes: its name or id
    voting_account: String,

    /// The committee member: its owner account (name or id)
    committee_member: String,

    /// true adds the vote, false takes it back
    #[arg(action = clap::ArgAction::Set)]
    approve: bool,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct VoteForWitnessArguments {
    /// The account that votes: its name or id
    voting_account: String,

    /// The witness: its owner account (name or id)
    witness: String,

    /// true adds the vote, false takes it back
    #[arg(action = clap::ArgAction::Set)]
    approve: bool,
    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::VoteForWitness(arguments) => arguments.write.read.output.format,
            Self::VoteForCommitteeMember(arguments) => arguments.write.read.output.format,
            Self::SetVotingProxy(arguments) => arguments.write.read.output.format,
            Self::SetDesiredWitnessAndCommitteeMemberCount(arguments) => {
                arguments.write.read.output.format
            }
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::VoteForWitness(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = votes::VoteForWitnessRequest {
                voting_account: arguments.voting_account.clone(),
                witness: arguments.witness.clone(),
                approve: arguments.approve,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = votes::vote_for_witness(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::VoteForCommitteeMember(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = votes::VoteForCommitteeMemberRequest {
                voting_account: arguments.voting_account.clone(),
                committee_member: arguments.committee_member.clone(),
                approve: arguments.approve,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = votes::vote_for_committee_member(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::SetVotingProxy(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = votes::SetVotingProxyRequest {
                account: arguments.account.clone(),
                voting_account: arguments.voting_account.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = votes::set_voting_proxy(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::SetDesiredWitnessAndCommitteeMemberCount(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = votes::SetDesiredCountsRequest {
                account: arguments.account.clone(),
                witnesses: arguments.witnesses,
                committee_members: arguments.committee_members,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = votes::set_desired_witness_and_committee_member_count(
                &mut api, &options, &request, &sessions,
            )
            .await
            .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
