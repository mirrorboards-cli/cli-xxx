//! `xxx wallet sell_asset|borrow_asset|borrow_asset_ext|cancel_order`, as cli_wallet's methods.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::market_writes;

use super::{WalletFormat, WriteArgs};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Place an order to sell an asset for another
    #[command(
        name = "sell_asset",
        after_long_help = "Examples:\n  xxx wallet sell_asset <SELLER> <AMOUNT_TO_SELL> <SELL_ASSET> <MIN_TO_RECEIVE> <RECEIVE_ASSET> --identity <IDENTITY> --preview"
    )]
    SellAsset(SellAssetArguments),

    /// Borrow a market-issued asset against collateral, or pay debt back (negative amounts)
    #[command(
        name = "borrow_asset",
        after_long_help = "Examples:\n  xxx wallet borrow_asset <BORROWER> <AMOUNT_TO_BORROW> <ASSET> <AMOUNT_OF_COLLATERAL> --identity <IDENTITY> --preview"
    )]
    BorrowAsset(BorrowAssetArguments),

    /// As borrow_asset, with additional options as JSON
    #[command(
        name = "borrow_asset_ext",
        after_long_help = "Examples:\n  xxx wallet borrow_asset_ext <BORROWER> <AMOUNT_TO_BORROW> <ASSET> <AMOUNT_OF_COLLATERAL> <EXTENSIONS> --identity <IDENTITY> --preview"
    )]
    BorrowAssetExt(BorrowAssetExtArguments),

    /// Cancel an order
    #[command(
        name = "cancel_order",
        after_long_help = "Examples:\n  xxx wallet cancel_order <ORDER_ID> --identity <IDENTITY> --preview"
    )]
    CancelOrder(CancelOrderArguments),
}

#[derive(Debug, Args)]
pub struct BorrowAssetArguments {
    /// The account that borrows: its name or id
    borrower: String,

    /// The amount of the market-issued asset to borrow, in whole units; negative pays debt back
    #[arg(allow_negative_numbers = true)]
    amount_to_borrow: String,

    /// The market-issued asset: its symbol or id
    asset: String,

    /// The collateral to add, in whole units of the asset's backing asset; negative takes
    /// collateral back
    #[arg(allow_negative_numbers = true)]
    amount_of_collateral: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct BorrowAssetExtArguments {
    /// The account that borrows: its name or id
    borrower: String,

    /// The amount of the market-issued asset to borrow, in whole units; negative pays debt back
    #[arg(allow_negative_numbers = true)]
    amount_to_borrow: String,

    /// The market-issued asset: its symbol or id
    asset: String,

    /// The collateral to add, in whole units of the asset's backing asset; negative takes
    /// collateral back
    #[arg(allow_negative_numbers = true)]
    amount_of_collateral: String,

    /// The additional options as JSON or @path.json, e.g. '{"target_collateral_ratio": 2500}'
    /// ('{}' for none)
    extensions: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct CancelOrderArguments {
    /// The id of the order, 1.7.N
    order_id: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct SellAssetArguments {
    /// The account that sells: its name or id
    seller: String,

    /// The amount to sell in whole units of the asset, e.g. 100.5
    amount_to_sell: String,

    /// The asset to sell: its symbol or id
    sell_asset: String,

    /// The least amount to get in return, in whole units of the asset
    min_to_receive: String,

    /// The asset to get: its symbol or id
    receive_asset: String,

    /// The order is cancelled by the chain after this many seconds; 0 keeps it until it is
    /// filled or cancelled
    #[arg(long, default_value_t = 0)]
    timeout_sec: u32,

    /// Include the order in the chain only if it is filled at once, instead of leaving what
    /// cannot be filled on the book
    #[arg(long)]
    fill_or_kill: bool,
    #[command(flatten)]
    write: WriteArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::SellAsset(arguments) => arguments.write.read.output.format,
            Self::BorrowAsset(arguments) => arguments.write.read.output.format,
            Self::BorrowAssetExt(arguments) => arguments.write.read.output.format,
            Self::CancelOrder(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::SellAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = market_writes::SellAssetRequest {
                seller: arguments.seller.clone(),
                amount_to_sell: arguments.amount_to_sell.clone(),
                sell_asset: arguments.sell_asset.clone(),
                min_to_receive: arguments.min_to_receive.clone(),
                receive_asset: arguments.receive_asset.clone(),
                timeout_sec: arguments.timeout_sec,
                fill_or_kill: arguments.fill_or_kill,
            };
            let sessions = arguments.write.signer.sessions();
            let sent = market_writes::sell_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::BorrowAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = market_writes::BorrowAssetRequest {
                borrower: arguments.borrower.clone(),
                amount_to_borrow: arguments.amount_to_borrow.clone(),
                asset: arguments.asset.clone(),
                amount_of_collateral: arguments.amount_of_collateral.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = market_writes::borrow_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::BorrowAssetExt(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = market_writes::BorrowAssetExtRequest {
                borrower: arguments.borrower.clone(),
                amount_to_borrow: arguments.amount_to_borrow.clone(),
                asset: arguments.asset.clone(),
                amount_of_collateral: arguments.amount_of_collateral.clone(),
                extensions: arguments.extensions.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = market_writes::borrow_asset_ext(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::CancelOrder(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = market_writes::CancelOrderRequest {
                order_id: arguments.order_id.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = market_writes::cancel_order(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
