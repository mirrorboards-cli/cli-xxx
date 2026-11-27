//! `xxx wallet get_witness|list_witnesses|get_committee_member|list_committee_members`: the
//! chain's governance.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::governance;

use super::{ReadArgs, WalletFormat};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The witness of an account, or a witness by its id
    #[command(
        name = "get_witness",
        after_long_help = "Examples:\n  xxx wallet get_witness 1.6.1 -o json"
    )]
    GetWitness(OwnerArgs),

    /// The witnesses' accounts and witness ids from a name on
    #[command(
        name = "list_witnesses",
        after_long_help = "Examples:\n  xxx wallet list_witnesses \"\" 50"
    )]
    ListWitnesses(LookupArgs),

    /// The committee member of an account, or a committee member by its id
    #[command(
        name = "get_committee_member",
        after_long_help = "Examples:\n  xxx wallet get_committee_member 1.5.0"
    )]
    GetCommitteeMember(OwnerArgs),

    /// The committee members' accounts and ids from a name on
    #[command(
        name = "list_committee_members",
        after_long_help = "Examples:\n  xxx wallet list_committee_members \"\" 50"
    )]
    ListCommitteeMembers(LookupArgs),
}

#[derive(Debug, Args)]
pub struct OwnerArgs {
    /// The owner's account name or id, or the witness (1.6.N) or committee member (1.5.N) id
    owner_account: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct LookupArgs {
    /// The account name to start at; "" starts at the beginning
    lowerbound: String,

    /// How many at most
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::GetWitness(arguments) | Self::GetCommitteeMember(arguments) => &arguments.read,
            Self::ListWitnesses(arguments) | Self::ListCommitteeMembers(arguments) => {
                &arguments.read
            }
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::GetWitness(arguments) => {
            let mut api = arguments.read.connect().await?;
            let witness = governance::get_witness(&mut api, &arguments.owner_account).await?;

            arguments.read.output.print(&witness)
        }
        Command::ListWitnesses(arguments) => {
            let mut api = arguments.read.connect().await?;
            let listed =
                governance::list_witnesses(&mut api, &arguments.lowerbound, arguments.limit)
                    .await?;

            arguments.read.output.print(&listed)
        }
        Command::GetCommitteeMember(arguments) => {
            let mut api = arguments.read.connect().await?;
            let member =
                governance::get_committee_member(&mut api, &arguments.owner_account).await?;

            arguments.read.output.print(&member)
        }
        Command::ListCommitteeMembers(arguments) => {
            let mut api = arguments.read.connect().await?;
            let listed = governance::list_committee_members(
                &mut api,
                &arguments.lowerbound,
                arguments.limit,
            )
            .await?;

            arguments.read.output.print(&listed)
        }
    }
}
