//! `xxx wallet create_fee_grant|update_fee_grant|revoke_fee_grant`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::fee_grant_writes;

use super::{WalletFormat, WriteArgs};
use crate::outcome::{CommandResult, Outcome};
use crate::session::session_error;

#[derive(Debug, Subcommand)]
// The variants share a prefix or a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// Let an account or a key pay data room family and tab fees from budgets in several assets
    #[command(
        name = "create_fee_grant",
        after_long_help = "Examples:\n  xxx wallet create_fee_grant ai-payer ai-payer ai-payee xxx-trial MBT:0.01 2026-12-01T00:00:00 --identity ai-payer --preview"
    )]
    CreateFeeGrant(CreateFeeGrantArguments),

    /// Change a fee grant; what is left out stays as it is
    #[command(
        name = "update_fee_grant",
        after_long_help = "Examples:\n  xxx wallet update_fee_grant ai-payer ai-payer 1.29.2 --identity ai-payer --preview"
    )]
    UpdateFeeGrant(UpdateFeeGrantArguments),

    /// Revoke a fee grant and the grants made from it (its grantor, or its parent's grantor)
    #[command(
        name = "revoke_fee_grant",
        after_long_help = "Examples:\n  xxx wallet revoke_fee_grant ai-payer ai-payer 1.29.2 --identity ai-payer --preview"
    )]
    RevokeFeeGrant(RevokeFeeGrantArguments),
}

#[derive(Debug, Args)]
pub struct CreateFeeGrantArguments {
    /// Who pays the fee of this operation: the grantor's account, or a fee grant made out to it
    /// (1.29.N)
    payer: String,

    /// The granting account
    grantor: String,

    /// Who may pay with the grant: an account name or id, or an MBT... key
    grantee: String,

    /// A name to tell the grant by
    label: String,

    /// The budgets, one per asset as asset:total[:per_period], joined with commas or as a JSON
    /// list, e.g. MBT:100:10,XPLN:500
    budgets: String,

    /// The grant pays nothing from this time on, UTC: 2026-12-01T00:00:00
    expiration: String,

    /// Delegate from this grant of the grantor instead of paying from the grantor's balance
    #[arg(long, value_name = "FEE_GRANT")]
    parent: Option<String>,

    /// The operations it pays for: a JSON list or numbers joined with commas, e.g. 80,81;
    /// without it, every operation a grant can pay for except tab_create (95) and tab_deposit (98),
    /// so the grant pays fees but neither opens nor tops up tabs
    #[arg(long)]
    operations: Option<String>,

    /// The length of the period the per-period budgets count in, in seconds; needed when a
    /// budget has a per_period
    #[arg(long, default_value_t = 0)]
    period_seconds: u32,

    /// Let an account grantee grant on from this grant
    #[arg(long)]
    can_delegate: bool,

    /// The most flags a key grantee may hold in the rooms it creates: a number, flags or roles
    /// (default 0)
    #[arg(long, value_name = "PERMISSIONS")]
    room_permissions: Option<String>,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct RevokeFeeGrantArguments {
    /// Who pays the fee of this operation: the caller's account, or a fee grant made out to it
    /// (1.29.N)
    payer: String,

    /// The account that revokes: the grant's grantor, or its parent's grantor
    caller: String,

    /// The fee grant's id, e.g. 1.29.0
    grant: String,

    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateFeeGrantArguments {
    /// Who pays the fee of this operation: the caller's account, or a fee grant made out to it
    /// (1.29.N)
    payer: String,

    /// The account that changes the grant: its grantor
    caller: String,

    /// The fee grant's id, e.g. 1.29.0
    grant: String,

    /// The new budgets, as for create: they replace the list. An asset that stays keeps what it
    /// has spent and gets its new total as what remains; an asset left out is dropped
    #[arg(long, value_name = "BUDGETS")]
    new_budgets: Option<String>,

    /// The new length of a period in seconds; 0 when no budget has a per_period any more
    #[arg(long)]
    new_period_seconds: Option<u32>,

    /// The new expiration, UTC: 2026-12-01T00:00:00
    #[arg(long, value_name = "TIME")]
    new_expiration: Option<String>,

    /// The operations it pays for: a JSON list or numbers joined with commas, e.g. 80,81
    #[arg(long)]
    new_operations: Option<String>,

    /// The most flags a key grantee may hold in the rooms it creates: a number, flags or roles
    #[arg(long, value_name = "PERMISSIONS")]
    new_room_permissions: Option<String>,

    /// The new label
    #[arg(long)]
    new_label: Option<String>,

    /// Whether an account grantee may grant on from this grant
    #[arg(long, value_name = "true|false")]
    new_can_delegate: Option<bool>,

    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::CreateFeeGrant(arguments) => arguments.write.read.output.format,
            Self::UpdateFeeGrant(arguments) => arguments.write.read.output.format,
            Self::RevokeFeeGrant(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::CreateFeeGrant(arguments) => {
            let options = arguments.write.options()?;

            let request = fee_grant_writes::CreateFeeGrantRequest {
                payer: arguments.payer.clone(),
                grantor: arguments.grantor.clone(),
                grantee: arguments.grantee.clone(),
                label: arguments.label.clone(),
                budgets: arguments.budgets.clone(),
                expiration: arguments.expiration.clone(),
                parent: arguments.parent.clone(),
                operations: arguments.operations.clone(),
                period_seconds: arguments.period_seconds,
                can_delegate: arguments.can_delegate,
                room_permissions: arguments.room_permissions.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            fee_grant_writes::create_fee_grant(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::UpdateFeeGrant(arguments) => {
            let options = arguments.write.options()?;

            let request = fee_grant_writes::UpdateFeeGrantRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                grant: arguments.grant.clone(),
                new_budgets: arguments.new_budgets.clone(),
                new_period_seconds: arguments.new_period_seconds,
                new_expiration: arguments.new_expiration.clone(),
                new_operations: arguments.new_operations.clone(),
                new_room_permissions: arguments.new_room_permissions.clone(),
                new_label: arguments.new_label.clone(),
                new_can_delegate: arguments.new_can_delegate,
            };
            let sessions = arguments.write.signer.sessions();
            fee_grant_writes::update_fee_grant(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
        Command::RevokeFeeGrant(arguments) => {
            let options = arguments.write.options()?;

            let request = fee_grant_writes::RevokeFeeGrantRequest {
                payer: arguments.payer.clone(),
                caller: arguments.caller.clone(),
                grant: arguments.grant.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            fee_grant_writes::revoke_fee_grant(&options, &request, &sessions)
                .await
                .map_err(session_error)?;

            Ok(Outcome::Done)
        }
    }
}
