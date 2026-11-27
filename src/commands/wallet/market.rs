//! `xxx wallet get_order_book|get_limit_orders|get_account_limit_orders|get_call_orders|
//! get_settle_orders|get_collateral_bids|get_market_history` and `get_htlc`: markets and
//! contracts.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::htlc;
use mirrornet_wallet_xxx_cli::market::{self, HistoryRange, PageStart};

use super::{ReadArgs, WalletFormat};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
// The variants share a prefix or a suffix because they are named after cli_wallet's methods.
#[allow(clippy::enum_variant_names)]
pub enum Command {
    /// The bids and asks of a market
    #[command(
        name = "get_order_book",
        after_long_help = "Examples:\n  xxx wallet get_order_book MBT USD"
    )]
    GetOrderBook(OrderBookArgs),

    /// The limit orders selling one asset for another
    #[command(
        name = "get_limit_orders",
        after_long_help = "Examples:\n  xxx wallet get_limit_orders MBT USD 20"
    )]
    GetLimitOrders(LimitOrdersArgs),

    /// An account's limit orders in a market, a page at a time
    #[command(
        name = "get_account_limit_orders",
        after_long_help = "Examples:\n  xxx wallet get_account_limit_orders ai-payer MBT USD"
    )]
    GetAccountLimitOrders(AccountLimitOrdersArgs),

    /// The margin positions of an asset, the first to be called first
    #[command(
        name = "get_call_orders",
        after_long_help = "Examples:\n  xxx wallet get_call_orders USD 20"
    )]
    GetCallOrders(AssetLimitArgs),

    /// The forced settlement orders of an asset, the earliest first
    #[command(
        name = "get_settle_orders",
        after_long_help = "Examples:\n  xxx wallet get_settle_orders USD 20"
    )]
    GetSettleOrders(AssetLimitArgs),

    /// The collateral bids on a globally settled asset
    #[command(
        name = "get_collateral_bids",
        after_long_help = "Examples:\n  xxx wallet get_collateral_bids USD"
    )]
    GetCollateralBids(CollateralBidsArgs),

    /// Open, high, low, close and volume of a market per bucket
    #[command(
        name = "get_market_history",
        after_long_help = "Examples:\n  xxx wallet get_market_history MBT USD 3600 2026-11-01T00:00:00 2026-11-28T00:00:00"
    )]
    GetMarketHistory(MarketHistoryArgs),

    /// A hashed time-lock contract, or null once it is redeemed or refunded
    #[command(
        name = "get_htlc",
        after_long_help = "Examples:\n  xxx wallet get_htlc 1.16.0"
    )]
    GetHtlc(HtlcArgs),
}

#[derive(Debug, Args)]
pub struct OrderBookArgs {
    /// The base asset's symbol or id
    base: String,

    /// The quote asset's symbol or id
    quote: String,

    /// The depth of the book, for bids and asks each (the node caps it at 50)
    #[arg(long, default_value_t = 50)]
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct LimitOrdersArgs {
    /// The asset being sold: symbol or id
    a: String,

    /// The asset being bought: symbol or id
    b: String,

    /// How many orders at most
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct AccountLimitOrdersArgs {
    /// The account's name or id
    account_name: String,

    /// The base asset's symbol or id
    base: String,

    /// The quote asset's symbol or id
    quote: String,

    /// How many orders at most
    #[arg(long, default_value_t = 101)]
    limit: u32,

    /// Start the page at this order (1.7.N); its price decides where the page starts
    #[arg(long, value_name = "ID")]
    ostart_id: Option<String>,

    /// Start the page at this price, as JSON or @path.json, when there is no valid --ostart-id
    #[arg(long, value_name = "PRICE")]
    ostart_price: Option<String>,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct AssetLimitArgs {
    /// The asset's symbol or id
    a: String,

    /// How many orders at most
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct CollateralBidsArgs {
    /// The market-issued asset's symbol or id
    asset: String,

    /// How many bids
    #[arg(long, default_value_t = 100)]
    limit: u32,

    /// The sequence number to start from
    #[arg(long, default_value_t = 0)]
    start: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct MarketHistoryArgs {
    /// The base asset's symbol or id
    symbol: String,

    /// The quote asset's symbol or id
    symbol2: String,

    /// The length of each bucket in seconds; the node serves only the lengths it tracks
    bucket: u32,

    /// The start of the time range, e.g. 2026-11-01T00:00:00
    start: String,

    /// The end of the time range
    end: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct HtlcArgs {
    /// The contract's id, 1.16.N
    htlc_id: String,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::GetOrderBook(arguments) => &arguments.read,
            Self::GetLimitOrders(arguments) => &arguments.read,
            Self::GetAccountLimitOrders(arguments) => &arguments.read,
            Self::GetCallOrders(arguments) | Self::GetSettleOrders(arguments) => &arguments.read,
            Self::GetCollateralBids(arguments) => &arguments.read,
            Self::GetMarketHistory(arguments) => &arguments.read,
            Self::GetHtlc(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::GetOrderBook(arguments) => {
            let mut api = arguments.read.connect().await?;
            let book = market::get_order_book(
                &mut api,
                &arguments.base,
                &arguments.quote,
                arguments.limit,
            )
            .await?;

            arguments.read.output.print(&book)
        }
        Command::GetLimitOrders(arguments) => {
            let mut api = arguments.read.connect().await?;
            let orders =
                market::get_limit_orders(&mut api, &arguments.a, &arguments.b, arguments.limit)
                    .await?;

            arguments.read.output.print(&orders)
        }
        Command::GetAccountLimitOrders(arguments) => {
            let mut api = arguments.read.connect().await?;
            let page_start = PageStart {
                order_id: arguments.ostart_id.as_deref(),
                price: arguments.ostart_price.as_deref(),
            };
            let orders = market::get_account_limit_orders(
                &mut api,
                &arguments.account_name,
                &arguments.base,
                &arguments.quote,
                arguments.limit,
                &page_start,
            )
            .await?;

            arguments.read.output.print(&orders)
        }
        Command::GetCallOrders(arguments) => {
            let mut api = arguments.read.connect().await?;
            let orders = market::get_call_orders(&mut api, &arguments.a, arguments.limit).await?;

            arguments.read.output.print(&orders)
        }
        Command::GetSettleOrders(arguments) => {
            let mut api = arguments.read.connect().await?;
            let orders = market::get_settle_orders(&mut api, &arguments.a, arguments.limit).await?;

            arguments.read.output.print(&orders)
        }
        Command::GetCollateralBids(arguments) => {
            let mut api = arguments.read.connect().await?;
            let bids = market::get_collateral_bids(
                &mut api,
                &arguments.asset,
                arguments.limit,
                arguments.start,
            )
            .await?;

            arguments.read.output.print(&bids)
        }
        Command::GetMarketHistory(arguments) => {
            let network = arguments.read.network_arguments()?;
            let range = HistoryRange {
                bucket: arguments.bucket,
                start: &arguments.start,
                end: &arguments.end,
            };
            let buckets =
                market::get_market_history(&network, &arguments.symbol, &arguments.symbol2, &range)
                    .await?;

            arguments.read.output.print(&buckets)
        }
        Command::GetHtlc(arguments) => {
            let mut api = arguments.read.connect().await?;
            let contract = htlc::get_htlc(&mut api, &arguments.htlc_id).await?;

            arguments.read.output.print(&contract)
        }
    }
}
