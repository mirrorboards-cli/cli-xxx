//! `xxx wallet list_assets|get_asset_count|get_asset|get_asset_id|get_asset_symbol|get_asset_name|
//! get_bitasset_data`: reads of assets.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::assets;

use super::{ReadArgs, WalletFormat};
use crate::outcome::CommandResult;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The assets from a symbol on
    #[command(
        name = "list_assets",
        after_long_help = "Examples:\n  xxx wallet list_assets \"\" 20"
    )]
    ListAssets(ListAssetsArgs),

    /// How many assets the chain has
    #[command(
        name = "get_asset_count",
        after_long_help = "Examples:\n  xxx wallet get_asset_count"
    )]
    GetAssetCount(ReadArgs),

    /// An asset by its symbol or id
    #[command(
        name = "get_asset",
        after_long_help = "Examples:\n  xxx wallet get_asset MBT\n  xxx wallet get_asset 1.3.0 -o json"
    )]
    GetAsset(AssetArgs),

    /// The id of an asset
    #[command(
        name = "get_asset_id",
        after_long_help = "Examples:\n  xxx wallet get_asset_id MBT"
    )]
    GetAssetId(AssetArgs),

    /// The symbol of an asset
    #[command(
        name = "get_asset_symbol",
        after_long_help = "Examples:\n  xxx wallet get_asset_symbol 1.3.0"
    )]
    GetAssetSymbol(AssetArgs),

    /// The name of an asset, which is its symbol
    #[command(
        name = "get_asset_name",
        after_long_help = "Examples:\n  xxx wallet get_asset_name 1.3.0"
    )]
    GetAssetName(AssetArgs),

    /// The market data of a market-issued asset: its feeds, settlement and options
    #[command(
        name = "get_bitasset_data",
        after_long_help = "Examples:\n  xxx wallet get_bitasset_data USD -o json"
    )]
    GetBitassetData(AssetArgs),
}

#[derive(Debug, Args)]
pub struct AssetArgs {
    /// The asset's symbol or id, e.g. MBT or 1.3.0
    asset_name_or_id: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct ListAssetsArgs {
    /// The symbol to start at; "" starts at the beginning
    lowerbound: String,

    /// How many assets at most
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::ListAssets(arguments) => &arguments.read,
            Self::GetAssetCount(read) => read,
            Self::GetAsset(arguments)
            | Self::GetAssetId(arguments)
            | Self::GetAssetSymbol(arguments)
            | Self::GetAssetName(arguments)
            | Self::GetBitassetData(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::ListAssets(arguments) => {
            let mut api = arguments.read.connect().await?;
            let listed =
                assets::list_assets(&mut api, &arguments.lowerbound, arguments.limit).await?;

            arguments.read.output.print(&listed)
        }
        Command::GetAssetCount(read) => {
            let mut api = read.connect().await?;
            let count = assets::get_asset_count(&mut api).await?;

            read.output.print(&count)
        }
        Command::GetAsset(arguments) => {
            let mut api = arguments.read.connect().await?;
            let asset = assets::get_asset(&mut api, &arguments.asset_name_or_id).await?;

            arguments.read.output.print(&asset)
        }
        Command::GetAssetId(arguments) => {
            let mut api = arguments.read.connect().await?;
            let id = assets::get_asset_id(&mut api, &arguments.asset_name_or_id).await?;

            arguments.read.output.print(&id)
        }
        Command::GetAssetSymbol(arguments) | Command::GetAssetName(arguments) => {
            let mut api = arguments.read.connect().await?;
            let symbol = assets::get_asset_symbol(&mut api, &arguments.asset_name_or_id).await?;

            arguments.read.output.print(&symbol)
        }
        Command::GetBitassetData(arguments) => {
            let mut api = arguments.read.connect().await?;
            let data = assets::get_bitasset_data(&mut api, &arguments.asset_name_or_id).await?;

            arguments.read.output.print(&data)
        }
    }
}
