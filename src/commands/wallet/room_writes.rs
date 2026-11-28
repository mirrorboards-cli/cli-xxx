//! `xxx wallet create_data_room|update_data_room|delete_data_room|add_data_room_member|update_data_room_member|remove_data_room_member|rotate_data_room_key|grant_content_card|revoke_content_card_grant|remove_content_card`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::room_writes;

use super::{WalletFormat, WriteArgs};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
// The variants share a prefix or a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// Create a data room (encrypted unless --public); its room key is sealed in the vault
    #[command(
        name = "create_data_room",
        after_long_help = "Examples:\n  xxx wallet create_data_room <PAYER> <CALLER> <OWNER> <NAME> <DESCRIPTION> <CALLER_PERMISSIONS> --identity <IDENTITY> --preview"
    )]
    CreateDataRoom(CreateDataRoomArguments),

    /// Rename, describe or hand over a data room (a hand-over cannot be combined with the others)
    #[command(
        name = "update_data_room",
        after_long_help = "Examples:\n  xxx wallet update_data_room <PAYER> <CALLER> <ROOM> --identity <IDENTITY> --preview"
    )]
    UpdateDataRoom(UpdateDataRoomArguments),

    /// Delete a data room with its cards, grants, key epochs and members (owner only)
    #[command(
        name = "delete_data_room",
        after_long_help = "Examples:\n  xxx wallet delete_data_room <PAYER> <CALLER> <ROOM> --identity <IDENTITY> --preview"
    )]
    DeleteDataRoom(DeleteDataRoomArguments),

    /// Add a member (an account or an MBT key); the vault seals the room key for it
    #[command(
        name = "add_data_room_member",
        after_long_help = "Examples:\n  xxx wallet add_data_room_member <PAYER> <CALLER> <ROOM> <MEMBER> <PERMISSIONS> --identity <IDENTITY> --preview"
    )]
    AddDataRoomMember(AddDataRoomMemberArguments),

    /// Set the permission flags of a member
    #[command(
        name = "update_data_room_member",
        after_long_help = "Examples:\n  xxx wallet update_data_room_member <PAYER> <CALLER> <ROOM> <MEMBER> <PERMISSIONS> --identity <IDENTITY> --preview"
    )]
    UpdateDataRoomMember(UpdateDataRoomMemberArguments),

    /// Remove a member; in an encrypted room the key is rotated in the same transaction
    #[command(
        name = "remove_data_room_member",
        after_long_help = "Examples:\n  xxx wallet remove_data_room_member <PAYER> <CALLER> <ROOM> <MEMBER> --identity <IDENTITY> --preview"
    )]
    RemoveDataRoomMember(RemoveDataRoomMemberArguments),

    /// Rotate the room key: a new envelope for every member, sealed in the vault
    #[command(
        name = "rotate_data_room_key",
        after_long_help = "Examples:\n  xxx wallet rotate_data_room_key <PAYER> <CALLER> <ROOM> --identity <IDENTITY> --preview"
    )]
    RotateDataRoomKey(RotateDataRoomKeyArguments),

    /// Share a card with an account or an MBT key; the vault seals the card's content key for it
    #[command(
        name = "grant_content_card",
        after_long_help = "Examples:\n  xxx wallet grant_content_card <PAYER> <CALLER> <CARD> <GRANTEE> --identity <IDENTITY> --preview"
    )]
    GrantContentCard(GrantContentCardArguments),

    /// Revoke a content card grant
    #[command(
        name = "revoke_content_card_grant",
        after_long_help = "Examples:\n  xxx wallet revoke_content_card_grant <PAYER> <CALLER> <GRANT> --identity <IDENTITY> --preview"
    )]
    RevokeContentCardGrant(RevokeContentCardGrantArguments),

    /// Remove a content card and its grants
    #[command(
        name = "remove_content_card",
        after_long_help = "Examples:\n  xxx wallet remove_content_card <PAYER> <CALLER> <CARD> --identity <IDENTITY> --preview"
    )]
    RemoveContentCard(RemoveContentCardArguments),
}

#[derive(Debug, Args)]
pub struct AddDataRoomMemberArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The data room's id, e.g. 1.24.0
    room: String,

    /// The new member: an account name or id, or an MBT... key
    member: String,

    /// The member's flags: a number such as 80, or names such as editor or
    /// CREATE_CONTENT,MANAGE_CONTENT
    permissions: String,

    /// Also seal the earlier epochs' keys the caller holds, so the member reads the room's
    /// history (cli_wallet's epoch_keys)
    #[arg(long)]
    with_history: bool,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct CreateDataRoomArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who creates the room: an account, or the MBT... key of an agent acting for the owner
    caller: String,

    /// The owner account; an account caller owns its rooms itself, so it must be the caller
    owner: String,

    /// The room's name, unique per owner
    name: String,

    /// Free-form description ("" for none)
    description: String,

    /// The flags of a key caller in the room (a number, flags or roles); an account caller is
    /// the owner and takes 0
    caller_permissions: String,

    /// A public room: no room key, so anyone can read it and the vault is not opened
    #[arg(long)]
    public: bool,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct DeleteDataRoomArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The data room's id, e.g. 1.24.0
    room: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct GrantContentCardArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key; it must read the card (a member of the card's
    /// epoch, or a grantee of the card)
    caller: String,

    /// The card's id, e.g. 1.27.0 (a card of an encrypted room)
    card: String,

    /// Who receives the card's content key: an account name or id, or an MBT... key
    grantee: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct RemoveContentCardArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The card's id, e.g. 1.27.0
    card: String,

    /// Remove only if the card is still at this revision; without it, the revision read now
    #[arg(long)]
    expected_revision: Option<u32>,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct RemoveDataRoomMemberArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The data room's id, e.g. 1.24.0
    room: String,

    /// The member: an account name or id, or an MBT... key
    member: String,

    /// Do not rotate the room key: the removed member keeps what its keys opened and can read
    /// what is written next
    #[arg(long)]
    no_rotate: bool,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct RevokeContentCardGrantArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The grant's id, e.g. 1.28.0
    grant: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct RotateDataRoomKeyArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The data room's id, e.g. 1.24.0
    room: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateDataRoomArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The data room's id, e.g. 1.24.0
    room: String,

    /// The new name
    #[arg(long)]
    new_name: Option<String>,

    /// The new description
    #[arg(long)]
    new_description: Option<String>,

    /// The new owner account (the owner only; in an encrypted room it must be a member)
    #[arg(long)]
    new_owner: Option<String>,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateDataRoomMemberArguments {
    /// Who pays: the caller's account, or a fee grant made out to the caller (1.29.N)
    payer: String,

    /// Who acts: an account, or an MBT... key
    caller: String,

    /// The data room's id, e.g. 1.24.0
    room: String,

    /// The member: an account name or id, or an MBT... key
    member: String,

    /// The member's new flags: a number such as 80, or names such as editor
    permissions: String,

    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::CreateDataRoom(arguments) => arguments.write.read.output.format,
            Self::UpdateDataRoom(arguments) => arguments.write.read.output.format,
            Self::DeleteDataRoom(arguments) => arguments.write.read.output.format,
            Self::AddDataRoomMember(arguments) => arguments.write.read.output.format,
            Self::UpdateDataRoomMember(arguments) => arguments.write.read.output.format,
            Self::RemoveDataRoomMember(arguments) => arguments.write.read.output.format,
            Self::RotateDataRoomKey(arguments) => arguments.write.read.output.format,
            Self::GrantContentCard(arguments) => arguments.write.read.output.format,
            Self::RevokeContentCardGrant(arguments) => arguments.write.read.output.format,
            Self::RemoveContentCard(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::CreateDataRoom(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::CreateDataRoomRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                owner: arguments.owner.clone(),
                name: arguments.name.clone(),
                description: arguments.description.clone(),
                caller_permissions: arguments.caller_permissions.clone(),
                public: arguments.public,
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::create_data_room(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::UpdateDataRoom(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::UpdateDataRoomRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                room: arguments.room.clone(),
                new_name: arguments.new_name.clone(),
                new_description: arguments.new_description.clone(),
                new_owner: arguments.new_owner.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::update_data_room(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::DeleteDataRoom(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::DeleteDataRoomRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                room: arguments.room.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::delete_data_room(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::AddDataRoomMember(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::AddDataRoomMemberRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                room: arguments.room.clone(),
                member: arguments.member.clone(),
                permissions: arguments.permissions.clone(),
                with_history: arguments.with_history,
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::add_data_room_member(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::UpdateDataRoomMember(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::UpdateDataRoomMemberRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                room: arguments.room.clone(),
                member: arguments.member.clone(),
                permissions: arguments.permissions.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::update_data_room_member(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::RemoveDataRoomMember(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::RemoveDataRoomMemberRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                room: arguments.room.clone(),
                member: arguments.member.clone(),
                no_rotate: arguments.no_rotate,
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::remove_data_room_member(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::RotateDataRoomKey(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::RotateDataRoomKeyRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                room: arguments.room.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::rotate_data_room_key(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::GrantContentCard(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::GrantContentCardRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                card: arguments.card.clone(),
                grantee: arguments.grantee.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::grant_content_card(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::RevokeContentCardGrant(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::RevokeContentCardGrantRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                grant: arguments.grant.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::revoke_content_card_grant(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::RemoveContentCard(arguments) => {
            let options = arguments.write.options()?;

            let request = room_writes::RemoveContentCardRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                card: arguments.card.clone(),
                expected_revision: arguments.expected_revision,
            };
            let sessions = arguments.write.signer.sessions();
            room_writes::remove_content_card(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
    }
}
