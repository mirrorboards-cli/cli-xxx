//! `xxx wallet <method>`: the methods of cli_wallet, literally (NX-2). A command keeps the
//! method's name, underscores included, because it is the name of an RPC method and not a phrase
//! of xxx; its positional arguments keep the method's order, and the arguments that have
//! defaults become flags named after them. The flows are `mirrornet_wallet_xxx_cli`; the keys
//! stay in vaults, so the wallet file's own methods have no command.
//!
//! The result prints as `-o fields` (one field per line, nested fields as `parent.child`, a
//! named exception of NX-9) or `-o json`, exactly as the node answers.

mod accounts;
mod assets;
mod chain;
mod governance;
mod history;
mod market;
mod messages;
mod rooms;
mod transactions;

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use graphene_chain_mirrornet_api::ChainApi;
use mirrornet_xxx_cli::node::{self, NetworkArguments};
use mirrornet_xxx_cli::output::{self as chain_output, Format as ChainFormat};
use serde_json::Value;

use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::Format;

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(flatten)]
    Chain(chain::Command),

    #[command(flatten)]
    Accounts(accounts::Command),

    #[command(flatten)]
    Assets(assets::Command),

    #[command(flatten)]
    Governance(governance::Command),

    #[command(flatten)]
    Transactions(transactions::Command),

    #[command(flatten)]
    History(history::Command),

    #[command(flatten)]
    Market(market::Command),

    #[command(flatten)]
    Messages(messages::Command),

    #[command(flatten)]
    Rooms(rooms::Command),
}

impl Command {
    pub fn output_format(&self) -> Format {
        let format = match self {
            Self::Chain(command) => command.format(),
            Self::Accounts(command) => command.format(),
            Self::Assets(command) => command.format(),
            Self::Governance(command) => command.format(),
            Self::Transactions(command) => command.format(),
            Self::History(command) => command.format(),
            Self::Market(command) => command.format(),
            Self::Messages(command) => command.format(),
            Self::Rooms(command) => command.format(),
        };

        match format {
            WalletFormat::Json => Format::Json,
            WalletFormat::Fields => Format::Text,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Chain(command) => runtime.block_on(chain::run(command)),
        Command::Accounts(command) => runtime.block_on(accounts::run(command)),
        Command::Assets(command) => runtime.block_on(assets::run(command)),
        Command::Governance(command) => runtime.block_on(governance::run(command)),
        Command::Transactions(command) => runtime.block_on(transactions::run(command)),
        Command::History(command) => runtime.block_on(history::run(command)),
        Command::Market(command) => runtime.block_on(market::run(command)),
        Command::Messages(command) => runtime.block_on(messages::run(command)),
        Command::Rooms(command) => runtime.block_on(rooms::run(command)),
    }
}

/// The formats of `xxx wallet`: one field per line, or the node's answer as JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum WalletFormat {
    /// One field per line, nested fields as parent.child
    #[default]
    Fields,
    /// One JSON object on standard output, as the node answers
    Json,
}

/// The format of a method's result.
#[derive(Debug, Args)]
pub struct WalletOutputArgs {
    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = WalletFormat::Fields,
        help_heading = "Output"
    )]
    pub format: WalletFormat,
}

impl WalletOutputArgs {
    /// Prints a method's result.
    pub fn print(&self, value: &Value) -> CommandResult {
        let format = match self.format {
            WalletFormat::Fields => ChainFormat::Fields,
            WalletFormat::Json => ChainFormat::Json,
        };
        chain_output::print(value, format);

        Ok(Outcome::Done)
    }
}

/// What a method that asks a node takes: the network and the format.
#[derive(Debug, Args)]
pub struct ReadArgs {
    #[command(flatten)]
    pub network: NetworkArgs,

    #[command(flatten)]
    pub output: WalletOutputArgs,
}

impl ReadArgs {
    /// The network, as the chain layer takes it.
    pub fn network_arguments(&self) -> Result<NetworkArguments, CommandError> {
        let name = &self.network.network;
        let found = find_network(name, &networks_file()?)?;

        Ok(NetworkArguments {
            network: name.clone(),
            description: found.as_runtime_network(),
        })
    }

    /// Connects to the node of the network.
    pub async fn connect(&self) -> Result<ChainApi, CommandError> {
        let network = self.network_arguments()?;
        let api = node::connect(&network).await?;

        Ok(api)
    }
}
