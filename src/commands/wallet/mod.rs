//! `xxx wallet <method>`: the methods of cli_wallet, literally (NX-2). A command keeps the
//! method's name, underscores included, because it is the name of an RPC method and not a phrase
//! of xxx; its positional arguments keep the method's order, and the arguments that have
//! defaults become flags named after them. The flows are `mirrornet_wallet_xxx_cli`; the keys
//! stay in vaults, so the wallet file's own methods have no command.
//!
//! The result prints as `-o fields` (one field per line, nested fields as `parent.child`, a
//! named exception of NX-9) or `-o json`, exactly as the node answers.

mod account_writes;
mod accounts;
mod asset_writes;
mod assets;
mod card_content;
mod chain;
mod fee_grant_writes;
mod governance;
mod history;
mod htlc_writes;
mod import_balance;
mod market;
mod market_writes;
mod messages;
mod proposals;
mod room_writes;
mod rooms;
mod storage;
mod transaction_writes;
mod transactions;
mod transfers;
mod votes;
mod witness_writes;

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use graphene_chain_mirrornet_api::ChainApi;
use mirrornet_xxx_cli::node::{self, NetworkArguments};
use mirrornet_xxx_cli::output::{self as chain_output, Format as ChainFormat};
use mirrornet_xxx_cli::read_options::ReadOptions;
use mirrornet_xxx_cli::write::{self, Sent, WriteOptions};
use serde_json::Value;

use crate::identity::{ActingIdentityArgs, FoundIdentity, acting_line, find_acting_identity};
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::Format;
use crate::secrets::VaultSecretArgs;
use crate::session::{CommandSessions, session_error};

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

    #[command(flatten)]
    Transfers(transfers::Command),

    #[command(flatten)]
    Storage(storage::Command),

    #[command(flatten)]
    Proposals(proposals::Command),

    #[command(flatten)]
    WitnessWrites(witness_writes::Command),

    #[command(flatten)]
    Votes(votes::Command),

    #[command(flatten)]
    HtlcWrites(htlc_writes::Command),

    #[command(flatten)]
    MarketWrites(market_writes::Command),

    #[command(flatten)]
    AssetWrites(asset_writes::Command),

    #[command(flatten)]
    AccountWrites(account_writes::Command),

    #[command(flatten)]
    RoomWrites(room_writes::Command),

    #[command(flatten)]
    FeeGrantWrites(fee_grant_writes::Command),

    #[command(flatten)]
    TransactionWrites(transaction_writes::Command),

    #[command(flatten)]
    ImportBalance(import_balance::Command),

    #[command(flatten)]
    CardContent(card_content::Command),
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
            Self::Transfers(command) => command.format(),
            Self::Storage(command) => command.format(),
            Self::Proposals(command) => command.format(),
            Self::WitnessWrites(command) => command.format(),
            Self::Votes(command) => command.format(),
            Self::HtlcWrites(command) => command.format(),
            Self::MarketWrites(command) => command.format(),
            Self::AssetWrites(command) => command.format(),
            Self::AccountWrites(command) => command.format(),
            Self::RoomWrites(command) => command.format(),
            Self::FeeGrantWrites(command) => command.format(),
            Self::TransactionWrites(command) => command.format(),
            Self::ImportBalance(command) => command.format(),
            Self::CardContent(command) => command.format(),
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
        Command::Transfers(command) => runtime.block_on(transfers::run(command)),
        Command::Storage(command) => runtime.block_on(storage::run(command)),
        Command::Proposals(command) => runtime.block_on(proposals::run(command)),
        Command::WitnessWrites(command) => runtime.block_on(witness_writes::run(command)),
        Command::Votes(command) => runtime.block_on(votes::run(command)),
        Command::HtlcWrites(command) => runtime.block_on(htlc_writes::run(command)),
        Command::MarketWrites(command) => runtime.block_on(market_writes::run(command)),
        Command::AssetWrites(command) => runtime.block_on(asset_writes::run(command)),
        Command::AccountWrites(command) => runtime.block_on(account_writes::run(command)),
        Command::RoomWrites(command) => runtime.block_on(room_writes::run(command)),
        Command::FeeGrantWrites(command) => runtime.block_on(fee_grant_writes::run(command)),
        Command::TransactionWrites(command) => runtime.block_on(transaction_writes::run(command)),
        Command::ImportBalance(command) => runtime.block_on(import_balance::run(command)),
        Command::CardContent(command) => runtime.block_on(card_content::run(command)),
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
        chain_output::print(value, self.chain_format());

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

impl WalletOutputArgs {
    /// The format as the chain layer takes it.
    pub fn chain_format(&self) -> ChainFormat {
        match self.format {
            WalletFormat::Fields => ChainFormat::Fields,
            WalletFormat::Json => ChainFormat::Json,
        }
    }
}

impl ReadArgs {
    /// The network and the format, as the chain layer's writes take them.
    pub fn read_options(&self) -> Result<ReadOptions, CommandError> {
        let network = self.network_arguments()?;

        Ok(ReadOptions {
            network,
            format: self.output.chain_format(),
        })
    }
}

/// The identity whose vault seals or opens something, without sending it: a locked vault opens
/// for this command only.
#[derive(Debug, Args)]
pub struct IdentityArgs {
    #[command(flatten)]
    pub identity: ActingIdentityArgs,

    #[command(flatten)]
    pub secrets: VaultSecretArgs,
}

impl IdentityArgs {
    /// The identity found in this computer's vaults, named on standard error.
    pub fn find(&self) -> Result<FoundIdentity, CommandError> {
        let vaults_directory = xkeys_session::vaults::default_directory()?;
        let found = find_acting_identity(&self.identity, &vaults_directory)?;
        eprintln!("{}", acting_line(&found, None));

        Ok(found)
    }

    pub fn sessions(&self) -> CommandSessions<'_> {
        CommandSessions {
            secrets: &self.secrets,
        }
    }
}

/// What a method that changes the chain takes: the identity that signs, `--preview` in place of
/// cli_wallet's `broadcast false`, the network and the format.
#[derive(Debug, Args)]
pub struct WriteArgs {
    #[command(flatten)]
    pub signer: IdentityArgs,

    /// Show what would change, and change nothing
    ///
    /// The node prepares the transaction (its fees and reference block) and it is shown; no
    /// vault opens and nothing is signed or sent, unless a memo has to be sealed.
    #[arg(long)]
    pub preview: bool,

    #[command(flatten)]
    pub read: ReadArgs,
}

impl WriteArgs {
    /// The write options of the chain layer, with the identity found in this computer's vaults.
    pub fn options(&self) -> Result<WriteOptions, CommandError> {
        let found = self.signer.find()?;

        Ok(WriteOptions {
            identity: format!("{}/{}", found.vault, found.identity.label),
            preview: self.preview,
            read: self.read.read_options()?,
        })
    }

    /// Prints what was sent: its transaction and block, or with `-o json` the transaction.
    /// Nothing after `--preview`, which printed the prepared transaction.
    pub fn print_sent(&self, sent: Option<&Sent>) -> CommandResult {
        let Some(sent) = sent else {
            return Ok(Outcome::Done);
        };
        write::print_sent(sent, self.read.output.chain_format())?;

        Ok(Outcome::Done)
    }
}

/// A key a method takes (cli-spec xxx.typ, `wallet`): MBT… as it is, or `<IDENTITY>[:<ROLE>]`,
/// the public key of that role of an identity of this computer's vaults, `default_role` without
/// a role. The identity's vault describes its keys, so a locked vault opens for the command, with
/// the secret flags `secrets` gives.
pub async fn chain_key(
    argument: &str,
    default_role: &str,
    secrets: &VaultSecretArgs,
) -> Result<String, CommandError> {
    let is_a_chain_key = xkeys_chain::keys::public_key_from_string(argument).is_ok();
    if is_a_chain_key {
        return Ok(argument.to_owned());
    }

    let in_its_vault = key_in_a_vault(argument)?;
    let sessions = CommandSessions { secrets };
    let key =
        mirrornet_wallet_xxx_cli::account_writes::key_of(&in_its_vault, default_role, &sessions)
            .await
            .map_err(session_error)?;

    Ok(key)
}

/// A key as the crate takes it: MBT… as it is, `<IDENTITY>[:<ROLE>]` as
/// `<VAULT>/<IDENTITY>[:<ROLE>]`, the vault found in this computer's vaults.
pub fn key_in_a_vault(argument: &str) -> Result<String, CommandError> {
    let is_a_chain_key = xkeys_chain::keys::public_key_from_string(argument).is_ok();
    if is_a_chain_key {
        return Ok(argument.to_owned());
    }

    let (identity, role) = match argument.split_once(':') {
        Some((identity, role)) => (identity, Some(role)),
        None => (argument, None),
    };

    let named = ActingIdentityArgs {
        identity: identity.to_owned(),
        vault: None,
    };
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let found = find_acting_identity(&named, &vaults_directory)?;

    let in_its_vault = format!("{}/{}", found.vault, found.identity.label);
    match role {
        Some(role) => Ok(format!("{in_its_vault}:{role}")),
        None => Ok(in_its_vault),
    }
}
