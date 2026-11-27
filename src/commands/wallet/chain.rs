//! `xxx wallet info|about|get_account_count|get_object|get_block|get_global_properties|
//! get_dynamic_global_properties`: reads of the chain itself.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::chain;

use super::{ReadArgs, WalletFormat};
use crate::outcome::{CommandResult, Outcome};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The head block, the chain, the next maintenance and the witnesses' participation
    #[command(name = "info", after_long_help = "Examples:\n  xxx wallet info")]
    Info(ReadArgs),

    /// This program, the network and the node's chain
    #[command(
        name = "about",
        after_long_help = "Examples:\n  xxx wallet about -o json"
    )]
    About(ReadArgs),

    /// How many accounts the chain has
    #[command(
        name = "get_account_count",
        after_long_help = "Examples:\n  xxx wallet get_account_count"
    )]
    GetAccountCount(ReadArgs),

    /// An object by its id; null when the chain has none of that id
    #[command(
        name = "get_object",
        after_long_help = "Examples:\n  xxx wallet get_object 1.2.6\n  xxx wallet get_object 2.1.0 -o json"
    )]
    GetObject(GetObjectArgs),

    /// A block with its id, the key that signed it and its transactions' ids
    #[command(
        name = "get_block",
        after_long_help = "Examples:\n  xxx wallet get_block 6 -o json"
    )]
    GetBlock(GetBlockArgs),

    /// The chain's parameters: fees, block interval, the active witnesses and committee
    #[command(
        name = "get_global_properties",
        after_long_help = "Examples:\n  xxx wallet get_global_properties -o json"
    )]
    GetGlobalProperties(ReadArgs),

    /// The chain's current state: the head block, its time and witness, the last irreversible block
    #[command(
        name = "get_dynamic_global_properties",
        after_long_help = "Examples:\n  xxx wallet get_dynamic_global_properties\n  xxx wallet get_dynamic_global_properties --watch"
    )]
    GetDynamicGlobalProperties(DynamicPropertiesArgs),
}

#[derive(Debug, Args)]
pub struct GetObjectArgs {
    /// The object's id, e.g. 1.2.6 (an account) or 2.1.0 (the dynamic global properties)
    id: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct GetBlockArgs {
    /// The height of the block
    num: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct DynamicPropertiesArgs {
    /// Follow the changes: a line per block, or with -o json an object per line
    #[arg(long)]
    watch: bool,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::Info(read)
            | Self::About(read)
            | Self::GetAccountCount(read)
            | Self::GetGlobalProperties(read) => read,
            Self::GetObject(arguments) => &arguments.read,
            Self::GetBlock(arguments) => &arguments.read,
            Self::GetDynamicGlobalProperties(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::Info(read) => {
            let mut api = read.connect().await?;
            let info = chain::info(&mut api).await?;

            read.output.print(&info)
        }
        Command::About(read) => {
            let api = read.connect().await?;
            let about = chain::about(&api, env!("CARGO_PKG_VERSION"), &read.network.network);

            read.output.print(&about)
        }
        Command::GetAccountCount(read) => {
            let mut api = read.connect().await?;
            let count = chain::get_account_count(&mut api).await?;

            read.output.print(&count)
        }
        Command::GetObject(arguments) => {
            let mut api = arguments.read.connect().await?;
            let objects = chain::get_object(&mut api, &arguments.id).await?;

            arguments.read.output.print(&objects)
        }
        Command::GetBlock(arguments) => {
            let mut api = arguments.read.connect().await?;
            let block = chain::get_block(&mut api, arguments.num).await?;

            arguments.read.output.print(&block)
        }
        Command::GetGlobalProperties(read) => {
            let mut api = read.connect().await?;
            let properties = chain::get_global_properties(&mut api).await?;

            read.output.print(&properties)
        }
        Command::GetDynamicGlobalProperties(arguments) => {
            dynamic_global_properties(arguments).await
        }
    }
}

async fn dynamic_global_properties(arguments: &DynamicPropertiesArgs) -> CommandResult {
    let mut api = arguments.read.connect().await?;

    if !arguments.watch {
        let properties = chain::get_dynamic_global_properties(&mut api).await?;

        return arguments.read.output.print(&properties);
    }

    let format = arguments.read.output.format;
    if format == WalletFormat::Fields {
        println!(
            "{}",
            watch_line(["BLOCK", "TIME", "WITNESS", "IRREVERSIBLE", "MISSED"])
        );
    }

    chain::watch_dynamic_global_properties(&mut api, |properties| {
        match format {
            WalletFormat::Json => println!("{}", serde_json::to_string(properties)?),
            WalletFormat::Fields => println!("{}", watched_line(properties)),
        }

        Ok(())
    })
    .await?;

    Ok(Outcome::Done)
}

/// One line of `--watch`: the block, its time and witness, the last irreversible block and how
/// many blocks were missed lately.
fn watched_line(properties: &serde_json::Value) -> String {
    let text = |name: &str| match &properties[name] {
        serde_json::Value::String(text) => text.clone(),
        other => other.to_string(),
    };

    let block = text("head_block_number");
    let time = text("time");
    let witness = text("current_witness");
    let irreversible = text("last_irreversible_block_num");
    let missed = text("recently_missed_count");

    watch_line([&block, &time, &witness, &irreversible, &missed])
}

fn watch_line(values: [&str; 5]) -> String {
    let [block, time, witness, irreversible, missed] = values;

    format!("{block:<10}  {time:<19}  {witness:<9}  {irreversible:<12}  {missed}")
}
