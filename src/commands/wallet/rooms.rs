//! `xxx wallet get_data_room*|get_content_card*|get_fee_grant*`: reads of data rooms, their
//! members and key epochs, content cards and their grants, and fee grants. A party is an
//! account's name or id, or a public key (MBT…).

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::rooms::{self, Page};

use super::{ReadArgs, WalletFormat};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
// The variants share prefixes because they are named after the methods of cli_wallet.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// A data room by its id
    #[command(
        name = "get_data_room_by_id",
        after_long_help = "Examples:\n  xxx wallet get_data_room_by_id 1.24.54"
    )]
    GetDataRoomById(ObjectArgs),

    /// The data rooms an account or key owns
    #[command(
        name = "get_data_rooms_by_owner",
        after_long_help = "Examples:\n  xxx wallet get_data_rooms_by_owner ai-payer --limit 10"
    )]
    GetDataRoomsByOwner(PartyPageArgs),

    /// The member records of a data room, the owner's included
    #[command(
        name = "get_data_room_members",
        after_long_help = "Examples:\n  xxx wallet get_data_room_members 1.24.54"
    )]
    GetDataRoomMembers(PartyPageArgs),

    /// The member record of one party in a data room
    #[command(
        name = "get_data_room_member",
        after_long_help = "Examples:\n  xxx wallet get_data_room_member 1.24.54 ai-payer"
    )]
    GetDataRoomMember(PairArgs),

    /// The data rooms a party is a member of
    #[command(
        name = "get_data_rooms_by_member",
        after_long_help = "Examples:\n  xxx wallet get_data_rooms_by_member ai-payer"
    )]
    GetDataRoomsByMember(PartyPageArgs),

    /// The key epoch records of a member of a data room, ordered by epoch
    #[command(
        name = "get_data_room_key_epochs",
        after_long_help = "Examples:\n  xxx wallet get_data_room_key_epochs 1.24.54 ai-payer"
    )]
    GetDataRoomKeyEpochs(KeyEpochsArgs),

    /// The key epoch record of a member for one epoch
    #[command(
        name = "get_data_room_key_epoch",
        after_long_help = "Examples:\n  xxx wallet get_data_room_key_epoch 1.24.54 1 ai-payer"
    )]
    GetDataRoomKeyEpoch(KeyEpochArgs),

    /// A content card by its id
    #[command(
        name = "get_content_card_by_id",
        after_long_help = "Examples:\n  xxx wallet get_content_card_by_id 1.27.0"
    )]
    GetContentCardById(ObjectArgs),

    /// The content cards of a data room
    #[command(
        name = "get_content_cards_by_room",
        after_long_help = "Examples:\n  xxx wallet get_content_cards_by_room 1.24.54"
    )]
    GetContentCardsByRoom(PartyPageArgs),

    /// The content cards a party authored
    #[command(
        name = "get_content_cards_by_author",
        after_long_help = "Examples:\n  xxx wallet get_content_cards_by_author ai-payer"
    )]
    GetContentCardsByAuthor(PartyPageArgs),

    /// The grants of a content card
    #[command(
        name = "get_content_card_grants_by_card",
        after_long_help = "Examples:\n  xxx wallet get_content_card_grants_by_card 1.27.0"
    )]
    GetContentCardGrantsByCard(PartyPageArgs),

    /// The grant of a content card to one grantee
    #[command(
        name = "get_content_card_grant",
        after_long_help = "Examples:\n  xxx wallet get_content_card_grant 1.27.0 ai-payee"
    )]
    GetContentCardGrant(PairArgs),

    /// The content card grants addressed to a party: what has been shared with it
    #[command(
        name = "get_content_card_grants_by_grantee",
        after_long_help = "Examples:\n  xxx wallet get_content_card_grants_by_grantee ai-payee"
    )]
    GetContentCardGrantsByGrantee(PartyPageArgs),

    /// A fee grant by its id
    #[command(
        name = "get_fee_grant_by_id",
        after_long_help = "Examples:\n  xxx wallet get_fee_grant_by_id 1.29.0"
    )]
    GetFeeGrantById(ObjectArgs),

    /// The fee grants an account gave
    #[command(
        name = "get_fee_grants_by_grantor",
        after_long_help = "Examples:\n  xxx wallet get_fee_grants_by_grantor ai-payer"
    )]
    GetFeeGrantsByGrantor(PartyPageArgs),

    /// The fee grants addressed to a party
    #[command(
        name = "get_fee_grants_by_grantee",
        after_long_help = "Examples:\n  xxx wallet get_fee_grants_by_grantee ai-payee"
    )]
    GetFeeGrantsByGrantee(PartyPageArgs),

    /// The fee grants passed on from a fee grant
    #[command(
        name = "get_fee_grants_by_parent",
        after_long_help = "Examples:\n  xxx wallet get_fee_grants_by_parent 1.29.0"
    )]
    GetFeeGrantsByParent(PartyPageArgs),
}

/// One object by its id: a data room (1.24.N), a content card (1.27.N) or a fee grant (1.29.N).
#[derive(Debug, Args)]
pub struct ObjectArgs {
    /// The object's id
    id: String,

    #[command(flatten)]
    read: ReadArgs,
}

/// The paging of cli_wallet's lists.
#[derive(Debug, Args)]
pub struct PagingArgs {
    /// The most objects to return; without it, the node's own maximum
    #[arg(long, value_name = "COUNT")]
    limit: Option<u32>,

    /// The id of the first object to return; without it, the first one
    #[arg(long, value_name = "ID")]
    start_id: Option<String>,
}

impl PagingArgs {
    fn page(&self) -> Page<'_> {
        Page {
            limit: self.limit,
            start_id: self.start_id.as_deref(),
        }
    }
}

/// A list of one party's or one object's records: a room, a card, a grant, an account or a key.
#[derive(Debug, Args)]
pub struct PartyPageArgs {
    /// The room, card or fee grant id, or the party: an account name or id, or a key (MBT…)
    of: String,

    #[command(flatten)]
    paging: PagingArgs,

    #[command(flatten)]
    read: ReadArgs,
}

/// One record of a party in a room, or of a grantee of a card.
#[derive(Debug, Args)]
pub struct PairArgs {
    /// The data room's or content card's id
    id: String,

    /// The member or grantee: an account name or id, or a public key (MBT…)
    party: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct KeyEpochsArgs {
    /// The data room's id
    room: String,

    /// The member: an account name or id, or a public key (MBT…)
    member: String,

    #[command(flatten)]
    paging: PagingArgs,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct KeyEpochArgs {
    /// The data room's id
    room: String,

    /// The key epoch's number
    epoch: u32,

    /// The member: an account name or id, or a public key (MBT…)
    member: String,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::GetDataRoomById(arguments)
            | Self::GetContentCardById(arguments)
            | Self::GetFeeGrantById(arguments) => &arguments.read,
            Self::GetDataRoomsByOwner(arguments)
            | Self::GetDataRoomMembers(arguments)
            | Self::GetDataRoomsByMember(arguments)
            | Self::GetContentCardsByRoom(arguments)
            | Self::GetContentCardsByAuthor(arguments)
            | Self::GetContentCardGrantsByCard(arguments)
            | Self::GetContentCardGrantsByGrantee(arguments)
            | Self::GetFeeGrantsByGrantor(arguments)
            | Self::GetFeeGrantsByGrantee(arguments)
            | Self::GetFeeGrantsByParent(arguments) => &arguments.read,
            Self::GetDataRoomMember(arguments) | Self::GetContentCardGrant(arguments) => {
                &arguments.read
            }
            Self::GetDataRoomKeyEpochs(arguments) => &arguments.read,
            Self::GetDataRoomKeyEpoch(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::GetDataRoomById(arguments) => {
            let mut api = arguments.read.connect().await?;
            let room = rooms::get_data_room_by_id(&mut api, &arguments.id).await?;

            arguments.read.output.print(&room)
        }
        Command::GetContentCardById(arguments) => {
            let mut api = arguments.read.connect().await?;
            let card = rooms::get_content_card_by_id(&mut api, &arguments.id).await?;

            arguments.read.output.print(&card)
        }
        Command::GetFeeGrantById(arguments) => {
            let mut api = arguments.read.connect().await?;
            let grant = rooms::get_fee_grant_by_id(&mut api, &arguments.id).await?;

            arguments.read.output.print(&grant)
        }
        Command::GetDataRoomMember(arguments) => {
            let mut api = arguments.read.connect().await?;
            let member =
                rooms::get_data_room_member(&mut api, &arguments.id, &arguments.party).await?;

            arguments.read.output.print(&member)
        }
        Command::GetContentCardGrant(arguments) => {
            let mut api = arguments.read.connect().await?;
            let grant =
                rooms::get_content_card_grant(&mut api, &arguments.id, &arguments.party).await?;

            arguments.read.output.print(&grant)
        }
        Command::GetDataRoomKeyEpochs(arguments) => {
            let mut api = arguments.read.connect().await?;
            let page = arguments.paging.page();
            let epochs = rooms::get_data_room_key_epochs(
                &mut api,
                &arguments.room,
                &arguments.member,
                &page,
            )
            .await?;

            arguments.read.output.print(&epochs)
        }
        Command::GetDataRoomKeyEpoch(arguments) => {
            let mut api = arguments.read.connect().await?;
            let epoch = rooms::get_data_room_key_epoch(
                &mut api,
                &arguments.room,
                arguments.epoch,
                &arguments.member,
            )
            .await?;

            arguments.read.output.print(&epoch)
        }
        Command::GetDataRoomsByOwner(arguments) => list(arguments, ListOf::DataRoomsByOwner).await,
        Command::GetDataRoomMembers(arguments) => list(arguments, ListOf::DataRoomMembers).await,
        Command::GetDataRoomsByMember(arguments) => {
            list(arguments, ListOf::DataRoomsByMember).await
        }
        Command::GetContentCardsByRoom(arguments) => {
            list(arguments, ListOf::ContentCardsByRoom).await
        }
        Command::GetContentCardsByAuthor(arguments) => {
            list(arguments, ListOf::ContentCardsByAuthor).await
        }
        Command::GetContentCardGrantsByCard(arguments) => {
            list(arguments, ListOf::ContentCardGrantsByCard).await
        }
        Command::GetContentCardGrantsByGrantee(arguments) => {
            list(arguments, ListOf::ContentCardGrantsByGrantee).await
        }
        Command::GetFeeGrantsByGrantor(arguments) => {
            list(arguments, ListOf::FeeGrantsByGrantor).await
        }
        Command::GetFeeGrantsByGrantee(arguments) => {
            list(arguments, ListOf::FeeGrantsByGrantee).await
        }
        Command::GetFeeGrantsByParent(arguments) => {
            list(arguments, ListOf::FeeGrantsByParent).await
        }
    }
}

/// The lists that take one id or party and a page.
enum ListOf {
    DataRoomsByOwner,
    DataRoomMembers,
    DataRoomsByMember,
    ContentCardsByRoom,
    ContentCardsByAuthor,
    ContentCardGrantsByCard,
    ContentCardGrantsByGrantee,
    FeeGrantsByGrantor,
    FeeGrantsByGrantee,
    FeeGrantsByParent,
}

async fn list(arguments: &PartyPageArgs, of: ListOf) -> CommandResult {
    let mut api = arguments.read.connect().await?;
    let page = arguments.paging.page();
    let who = arguments.of.as_str();

    let listed = match of {
        ListOf::DataRoomsByOwner => rooms::get_data_rooms_by_owner(&mut api, who, &page).await?,
        ListOf::DataRoomMembers => rooms::get_data_room_members(&mut api, who, &page).await?,
        ListOf::DataRoomsByMember => rooms::get_data_rooms_by_member(&mut api, who, &page).await?,
        ListOf::ContentCardsByRoom => {
            rooms::get_content_cards_by_room(&mut api, who, &page).await?
        }
        ListOf::ContentCardsByAuthor => {
            rooms::get_content_cards_by_author(&mut api, who, &page).await?
        }
        ListOf::ContentCardGrantsByCard => {
            rooms::get_content_card_grants_by_card(&mut api, who, &page).await?
        }
        ListOf::ContentCardGrantsByGrantee => {
            rooms::get_content_card_grants_by_grantee(&mut api, who, &page).await?
        }
        ListOf::FeeGrantsByGrantor => {
            rooms::get_fee_grants_by_grantor(&mut api, who, &page).await?
        }
        ListOf::FeeGrantsByGrantee => {
            rooms::get_fee_grants_by_grantee(&mut api, who, &page).await?
        }
        ListOf::FeeGrantsByParent => rooms::get_fee_grants_by_parent(&mut api, who, &page).await?,
    };

    arguments.read.output.print(&listed)
}
