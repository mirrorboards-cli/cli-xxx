//! `xxx wallet import_balance <ACCOUNT>`: the genesis balances under the keys of the identity
//! claimed into an account. The identity's keys come from its vault's session, which opens even
//! for a preview, to learn them.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::import_balance;

use super::{WalletFormat, WriteArgs};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Claim the balances genesis put under an identity's keys into an account
    #[command(
        name = "import_balance",
        after_long_help = "Examples:\n  xxx wallet import_balance ai-payer --identity ai-payer --preview"
    )]
    ImportBalance(ImportBalanceArgs),
}

#[derive(Debug, Args)]
pub struct ImportBalanceArgs {
    /// The account the balances go to: its name or id
    name_or_id: String,

    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::ImportBalance(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::ImportBalance(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let sessions = arguments.write.signer.sessions();
            import_balance::import_balance(&mut api, &options, &arguments.name_or_id, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
    }
}
