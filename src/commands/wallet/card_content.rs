//! `xxx wallet create_content_card|update_content_card`: the sealed content of a card of an
//! encrypted room, kept on the room's XGit (`xxx card read` reads it).

use std::path::PathBuf;

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::card_content;

use super::{WalletFormat, WriteArgs};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a content card in a room: its content, sealed in the vault with a new key, goes to the room's XGit
    #[command(
        name = "create_content_card",
        after_long_help = "Examples:\n  xxx wallet create_content_card ai-payer ai-payer 1.24.12532 report.pdf --type application/pdf --identity ai-payer"
    )]
    CreateContentCard(CreateContentCardArguments),

    /// Change a content card: new content, sealed in the vault with a new key, its type or its description
    #[command(
        name = "update_content_card",
        after_long_help = "Examples:\n  xxx wallet update_content_card ai-payer ai-payer 1.27.0 --description \"second draft\" --identity ai-payer --preview"
    )]
    UpdateContentCard(UpdateContentCardArguments),
}

#[derive(Debug, Args)]
pub struct CreateContentCardArguments {
    /// Who pays: the author's account, or a fee grant made out to it (1.29.N)
    payer: String,

    /// Who writes the card: an account with create_content in the room
    author: String,

    /// The data room, 1.24.N
    room: String,

    /// The content, at most 64 MiB; a larger file belongs in xxx git upload
    file: PathBuf,

    /// The card's public type, e.g. application/pdf
    #[arg(long = "type", value_name = "TYPE")]
    content_type: String,

    /// Public; anything confidential belongs in the content
    #[arg(long, value_name = "TEXT", default_value = "")]
    description: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateContentCardArguments {
    /// Who pays: the caller's account, or a fee grant made out to it (1.29.N)
    payer: String,

    /// Who changes the card: its author, or an account with manage_content in the room
    caller: String,

    /// The card, 1.27.N
    card: String,

    /// New content: sealed with a new key in the room's current epoch; the chain drops the card's
    /// grants, and the command names them to grant again
    #[arg(long, value_name = "FILE")]
    file: Option<PathBuf>,

    /// The card's new public type
    #[arg(long = "type", value_name = "TYPE")]
    content_type: Option<String>,

    /// The card's new public description
    #[arg(long, value_name = "TEXT")]
    description: Option<String>,

    /// Change only a card still at this revision
    #[arg(long, value_name = "N")]
    expected_revision: Option<u32>,

    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::CreateContentCard(arguments) => arguments.write.read.output.format,
            Self::UpdateContentCard(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::CreateContentCard(arguments) => {
            let options = arguments.write.options()?;

            let request = card_content::CreateContentCardRequest {
                payer: arguments.payer.clone(),
                author: arguments.author.clone(),
                room: arguments.room.clone(),
                file: arguments.file.clone(),
                content_type: arguments.content_type.clone(),
                description: arguments.description.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            card_content::create_content_card(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::UpdateContentCard(arguments) => {
            let options = arguments.write.options()?;

            let request = card_content::UpdateContentCardRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                card: arguments.card.clone(),
                file: arguments.file.clone(),
                content_type: arguments.content_type.clone(),
                description: arguments.description.clone(),
                expected_revision: arguments.expected_revision,
            };
            let sessions = arguments.write.signer.sessions();
            card_content::update_content_card(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
    }
}
