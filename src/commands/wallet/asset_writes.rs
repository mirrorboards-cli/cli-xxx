//! `xxx wallet create_asset|update_asset|update_asset_issuer|update_bitasset|update_asset_feed_producers|publish_asset_feed|issue_asset|reserve_asset|fund_asset_fee_pool|claim_asset_fee_pool|global_settle_asset|settle_asset|bid_collateral|whitelist_account`, as cli_wallet's methods.

use clap::{Args, Subcommand, ValueEnum};
use mirrornet_wallet_xxx_cli::asset_writes;

use super::{WalletFormat, WriteArgs};
use crate::outcome::CommandResult;
use crate::session::session_error;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create an asset; its options are JSON (core_exchange_rate required)
    #[command(
        name = "create_asset",
        after_long_help = "Examples:\n  xxx wallet create_asset <ISSUER> <SYMBOL> <PRECISION> <COMMON> --identity <IDENTITY> --preview"
    )]
    CreateAsset(CreateAssetArguments),

    /// Change an asset's options; the fields left out keep their value
    #[command(
        name = "update_asset",
        after_long_help = "Examples:\n  xxx wallet update_asset <ASSET> <NEW_OPTIONS> --identity <IDENTITY> --preview"
    )]
    UpdateAsset(UpdateAssetArguments),

    /// Hand an asset over to another issuer (signed by the issuer's owner key)
    #[command(
        name = "update_asset_issuer",
        after_long_help = "Examples:\n  xxx wallet update_asset_issuer <ASSET> <NEW_ISSUER> --identity <IDENTITY> --preview"
    )]
    UpdateAssetIssuer(UpdateAssetIssuerArguments),

    /// Change the options of a market-issued asset; the fields left out keep their value
    #[command(
        name = "update_bitasset",
        after_long_help = "Examples:\n  xxx wallet update_bitasset <ASSET> <NEW_OPTIONS> --identity <IDENTITY> --preview"
    )]
    UpdateBitasset(UpdateBitassetArguments),

    /// Replace the accounts that may publish feeds of a market-issued asset
    #[command(
        name = "update_asset_feed_producers",
        after_long_help = "Examples:\n  xxx wallet update_asset_feed_producers <ASSET> <PRODUCERS> --identity <IDENTITY> --preview"
    )]
    UpdateAssetFeedProducers(UpdateAssetFeedProducersArguments),

    /// Publish a price feed of a market-issued asset
    #[command(
        name = "publish_asset_feed",
        after_long_help = "Examples:\n  xxx wallet publish_asset_feed <PUBLISHING_ACCOUNT> <ASSET> <FEED> --identity <IDENTITY> --preview"
    )]
    PublishAssetFeed(PublishAssetFeedArguments),

    /// Create new supply of an asset in an account, with an optional sealed memo
    #[command(
        name = "issue_asset",
        after_long_help = "Examples:\n  xxx wallet issue_asset <TO_ACCOUNT> <AMOUNT> <ASSET> <MEMO> --identity <IDENTITY> --preview"
    )]
    IssueAsset(IssueAssetArguments),

    /// Take an amount of an asset out of supply
    #[command(
        name = "reserve_asset",
        after_long_help = "Examples:\n  xxx wallet reserve_asset <FROM> <AMOUNT> <ASSET> --identity <IDENTITY> --preview"
    )]
    ReserveAsset(ReserveAssetArguments),

    /// Add MBT to the pool that pays an asset's fees
    #[command(
        name = "fund_asset_fee_pool",
        after_long_help = "Examples:\n  xxx wallet fund_asset_fee_pool <FROM> <ASSET> <AMOUNT> --identity <IDENTITY> --preview"
    )]
    FundAssetFeePool(FundAssetFeePoolArguments),

    /// Take MBT out of an asset's fee pool back to its issuer
    #[command(
        name = "claim_asset_fee_pool",
        after_long_help = "Examples:\n  xxx wallet claim_asset_fee_pool <ASSET> <AMOUNT> --identity <IDENTITY> --preview"
    )]
    ClaimAssetFeePool(ClaimAssetFeePoolArguments),

    /// Settle every position of a market-issued asset at a price
    #[command(
        name = "global_settle_asset",
        after_long_help = "Examples:\n  xxx wallet global_settle_asset <ASSET> <SETTLE_PRICE> --identity <IDENTITY> --preview"
    )]
    GlobalSettleAsset(GlobalSettleAssetArguments),

    /// Ask to settle an amount of a market-issued asset for its collateral
    #[command(
        name = "settle_asset",
        after_long_help = "Examples:\n  xxx wallet settle_asset <ACCOUNT> <AMOUNT> <ASSET> --identity <IDENTITY> --preview"
    )]
    SettleAsset(SettleAssetArguments),

    /// Bid collateral to take over the debt of a globally settled asset
    #[command(
        name = "bid_collateral",
        after_long_help = "Examples:\n  xxx wallet bid_collateral <BIDDER> <DEBT_AMOUNT> <DEBT_ASSET> <ADDITIONAL_COLLATERAL> --identity <IDENTITY> --preview"
    )]
    BidCollateral(BidCollateralArguments),

    /// White- or blacklist an account for the assets of the authorizing account
    #[command(
        name = "whitelist_account",
        after_long_help = "Examples:\n  xxx wallet whitelist_account <AUTHORIZING_ACCOUNT> <ACCOUNT_TO_LIST> <NEW_LISTING_STATUS> --identity <IDENTITY> --preview"
    )]
    WhitelistAccount(WhitelistAccountArguments),
}

#[derive(Debug, Args)]
pub struct BidCollateralArguments {
    /// The account that bids: its name or id
    bidder: String,

    /// The amount of debt to cover, in whole units of the debt asset
    debt_amount: String,

    /// The market-issued asset's symbol or id
    debt_asset: String,

    /// The collateral to add, in whole units of the asset's backing asset
    additional_collateral: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct ClaimAssetFeePoolArguments {
    /// The asset whose fee pool is drained: its symbol or id
    asset: String,

    /// The amount in whole MBT, e.g. 100.5
    amount: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct CreateAssetArguments {
    /// The account that pays the fee and becomes the asset's issuer: its name or id
    issuer: String,

    /// The new asset's symbol, e.g. XXTESTA
    symbol: String,

    /// The number of decimals of the asset, 12 at most
    precision: u8,

    /// The asset options required for every asset, as JSON or @path.json. Fields left out get
    /// cli_wallet's defaults (max_supply 1000000000000000, issuer_permissions 79, flags 0, no
    /// fees, no lists); core_exchange_rate has none and is required: the price of the new asset
    /// in MBT, written as if the new asset had the id 1.3.N+1 (the chain fills in the real id)
    common: String,

    /// The options of a market-issued asset, as JSON or @path.json; fields left out get
    /// cli_wallet's defaults (feed_lifetime_sec 86400, minimum_feeds 1,
    /// force_settlement_delay_sec 86400, force_settlement_offset_percent 0,
    /// maximum_force_settlement_volume 2000, short_backing_asset 1.3.0)
    #[arg(long, value_name = "JSON")]
    bitasset_opts: Option<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct FundAssetFeePoolArguments {
    /// The account that pays MBT into the pool: its name or id
    from: String,

    /// The asset whose fee pool is funded: its symbol or id
    asset: String,

    /// The amount in whole MBT, e.g. 100.5
    amount: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct GlobalSettleAssetArguments {
    /// The market-issued asset's symbol or id
    asset: String,

    /// The settlement price as JSON or @path.json:
    /// {"base":{"amount":N,"asset_id":"1.3.N"},"quote":{"amount":N,"asset_id":"1.3.0"}}, amounts
    /// in the assets' smallest units
    settle_price: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct IssueAssetArguments {
    /// The account that receives the new supply: its name or id
    to_account: String,

    /// The amount in whole units of the asset, e.g. 100.5
    amount: String,

    /// The asset's symbol or id
    asset: String,

    /// The memo, sealed from the issuer's memo key for the recipient; "" for none
    memo: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct PublishAssetFeedArguments {
    /// The account that publishes the feed: its name or id
    publishing_account: String,

    /// The market-issued asset's symbol or id
    asset: String,

    /// The feed as JSON or @path.json: settlement_price and core_exchange_rate (prices:
    /// {"base":{"amount":N,"asset_id":"1.3.N"},"quote":{...}}), maintenance_collateral_ratio
    /// (default 1750) and maximum_short_squeeze_ratio (default 1500)
    feed: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct ReserveAssetArguments {
    /// The account whose amount is taken out of supply: its name or id
    from: String,

    /// The amount in whole units of the asset
    amount: String,

    /// The asset's symbol or id
    asset: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct SettleAssetArguments {
    /// The account that settles: its name or id
    account: String,

    /// The amount in whole units of the asset
    amount: String,

    /// The market-issued asset's symbol or id
    asset: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateAssetArguments {
    /// The asset's symbol or id
    asset: String,

    /// The new options as JSON or @path.json. Fields left out keep the asset's current value
    /// (cli_wallet would reset them to defaults)
    new_options: String,

    /// Not supported since the chain's hard fork: cli_wallet refuses it too. Use
    /// update_asset_issuer
    #[arg(long, value_name = "ACCOUNT")]
    new_issuer: Option<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateAssetFeedProducersArguments {
    /// The market-issued asset's symbol or id
    asset: String,

    /// The accounts allowed to publish feeds, as a JSON list of names or ids, e.g.
    /// '["alice","1.2.7"]', or @path.json; replaces the current list
    producers: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateAssetIssuerArguments {
    /// The asset's symbol or id
    asset: String,

    /// The account that becomes the issuer: its name or id
    new_issuer: String,
    /// network
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct UpdateBitassetArguments {
    /// The market-issued asset's symbol or id
    asset: String,

    /// The new bitasset options as JSON or @path.json. Fields left out keep the current value
    /// (cli_wallet would reset them to defaults)
    new_options: String,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Debug, Args)]
pub struct WhitelistAccountArguments {
    /// The account that lists: its name or id
    authorizing_account: String,

    /// The account that is listed: its name or id
    account_to_list: String,

    /// What the authorizing account thinks of it
    #[arg(value_enum)]
    new_listing_status: Listing,
    #[command(flatten)]
    write: WriteArgs,
}

/// cli_wallet's `account_whitelist_operation::account_listing`, under its own names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Listing {
    #[value(name = "no_listing")]
    Unlisted,
    #[value(name = "white_listed")]
    Whitelisted,
    #[value(name = "black_listed")]
    Blacklisted,
    #[value(name = "white_and_black_listed")]
    WhitelistedAndBlacklisted,
}

impl From<Listing> for asset_writes::Listing {
    fn from(listing: Listing) -> Self {
        match listing {
            Listing::Unlisted => Self::Unlisted,
            Listing::Whitelisted => Self::Whitelisted,
            Listing::Blacklisted => Self::Blacklisted,
            Listing::WhitelistedAndBlacklisted => Self::WhitelistedAndBlacklisted,
        }
    }
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        match self {
            Self::CreateAsset(arguments) => arguments.write.read.output.format,
            Self::UpdateAsset(arguments) => arguments.write.read.output.format,
            Self::UpdateAssetIssuer(arguments) => arguments.write.read.output.format,
            Self::UpdateBitasset(arguments) => arguments.write.read.output.format,
            Self::UpdateAssetFeedProducers(arguments) => arguments.write.read.output.format,
            Self::PublishAssetFeed(arguments) => arguments.write.read.output.format,
            Self::IssueAsset(arguments) => arguments.write.read.output.format,
            Self::ReserveAsset(arguments) => arguments.write.read.output.format,
            Self::FundAssetFeePool(arguments) => arguments.write.read.output.format,
            Self::ClaimAssetFeePool(arguments) => arguments.write.read.output.format,
            Self::GlobalSettleAsset(arguments) => arguments.write.read.output.format,
            Self::SettleAsset(arguments) => arguments.write.read.output.format,
            Self::BidCollateral(arguments) => arguments.write.read.output.format,
            Self::WhitelistAccount(arguments) => arguments.write.read.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::CreateAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::CreateAssetRequest {
                issuer: arguments.issuer.clone(),
                symbol: arguments.symbol.clone(),
                precision: arguments.precision,
                common: arguments.common.clone(),
                bitasset_opts: arguments.bitasset_opts.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::create_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpdateAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::UpdateAssetRequest {
                asset: arguments.asset.clone(),
                new_options: arguments.new_options.clone(),
                new_issuer: arguments.new_issuer.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::update_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpdateAssetIssuer(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::UpdateAssetIssuerRequest {
                asset: arguments.asset.clone(),
                new_issuer: arguments.new_issuer.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::update_asset_issuer(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpdateBitasset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::UpdateBitassetRequest {
                asset: arguments.asset.clone(),
                new_options: arguments.new_options.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::update_bitasset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::UpdateAssetFeedProducers(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::UpdateAssetFeedProducersRequest {
                asset: arguments.asset.clone(),
                producers: arguments.producers.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent =
                asset_writes::update_asset_feed_producers(&mut api, &options, &request, &sessions)
                    .await
                    .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::PublishAssetFeed(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::PublishAssetFeedRequest {
                publishing_account: arguments.publishing_account.clone(),
                asset: arguments.asset.clone(),
                feed: arguments.feed.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::publish_asset_feed(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::IssueAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::IssueAssetRequest {
                to_account: arguments.to_account.clone(),
                amount: arguments.amount.clone(),
                asset: arguments.asset.clone(),
                memo: arguments.memo.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::issue_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::ReserveAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::ReserveAssetRequest {
                from: arguments.from.clone(),
                amount: arguments.amount.clone(),
                asset: arguments.asset.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::reserve_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::FundAssetFeePool(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::FundAssetFeePoolRequest {
                from: arguments.from.clone(),
                asset: arguments.asset.clone(),
                amount: arguments.amount.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::fund_asset_fee_pool(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::ClaimAssetFeePool(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::ClaimAssetFeePoolRequest {
                asset: arguments.asset.clone(),
                amount: arguments.amount.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::claim_asset_fee_pool(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::GlobalSettleAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::GlobalSettleAssetRequest {
                asset: arguments.asset.clone(),
                settle_price: arguments.settle_price.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::global_settle_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::SettleAsset(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::SettleAssetRequest {
                account: arguments.account.clone(),
                amount: arguments.amount.clone(),
                asset: arguments.asset.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::settle_asset(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::BidCollateral(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::BidCollateralRequest {
                bidder: arguments.bidder.clone(),
                debt_amount: arguments.debt_amount.clone(),
                debt_asset: arguments.debt_asset.clone(),
                additional_collateral: arguments.additional_collateral.clone(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::bid_collateral(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
        Command::WhitelistAccount(arguments) => {
            let options = arguments.write.options()?;
            let mut api = arguments.write.read.connect().await?;

            let request = asset_writes::WhitelistAccountRequest {
                authorizing_account: arguments.authorizing_account.clone(),
                account_to_list: arguments.account_to_list.clone(),
                new_listing_status: arguments.new_listing_status.into(),
            };
            let sessions = arguments.write.signer.sessions();
            let sent = asset_writes::whitelist_account(&mut api, &options, &request, &sessions)
                .await
                .map_err(session_error)?;

            arguments.write.print_sent(sent.as_ref())
        }
    }
}
