//! `xxx wallet get_account|…|is_public_key_registered`: reads of accounts.

use clap::{Args, Subcommand};
use mirrornet_wallet_xxx_cli::accounts;

use super::{ReadArgs, WalletFormat, chain_key};
use crate::outcome::CommandResult;
use crate::secrets::VaultSecretArgs;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// An account by its name or id
    #[command(
        name = "get_account",
        after_long_help = "Examples:\n  xxx wallet get_account ai-payer\n  xxx wallet get_account 1.2.6 -o json"
    )]
    GetAccount(AccountArgs),

    /// The id of an account
    #[command(
        name = "get_account_id",
        after_long_help = "Examples:\n  xxx wallet get_account_id ai-payer"
    )]
    GetAccountId(AccountArgs),

    /// The name of an account
    #[command(
        name = "get_account_name",
        after_long_help = "Examples:\n  xxx wallet get_account_name 1.2.12"
    )]
    GetAccountName(AccountArgs),

    /// An account with its balances, orders, votes, proposals and the objects around it
    #[command(
        name = "get_full_account",
        after_long_help = "Examples:\n  xxx wallet get_full_account ai-payer -o json"
    )]
    GetFullAccount(AccountArgs),

    /// The accounts' names and ids from a name on
    #[command(
        name = "list_accounts",
        after_long_help = "Examples:\n  xxx wallet list_accounts ai- 10\n  xxx wallet list_accounts \"\" 100 -o json"
    )]
    ListAccounts(ListAccountsArgs),

    /// The nonzero balances of an account, one per asset
    #[command(
        name = "list_account_balances",
        after_long_help = "Examples:\n  xxx wallet list_account_balances ai-payer"
    )]
    ListAccountBalances(AccountArgs),

    /// The accounts of this computer's identities on the network, from their vaults' catalogs
    #[command(
        name = "list_my_accounts",
        after_long_help = "Examples:\n  xxx wallet list_my_accounts"
    )]
    ListMyAccounts(ReadArgs),

    /// The vesting balances of an account, or one vesting balance by its id
    #[command(
        name = "get_vesting_balances",
        after_long_help = "Examples:\n  xxx wallet get_vesting_balances ai-payer"
    )]
    GetVestingBalances(VestingBalancesArgs),

    /// A map an account stored with custom operations
    #[command(
        name = "get_account_storage",
        after_long_help = "Examples:\n  xxx wallet get_account_storage ai-payer settings"
    )]
    GetAccountStorage(AccountStorageArgs),

    /// For each key, the accounts that name it in their authorities or as a memo key
    #[command(
        name = "get_key_references",
        after_long_help = "Examples:\n  xxx wallet get_key_references MBT6PF4JKb6YBFmTmLs8FbTsewUMmCMKP8hKB3UFCB58Tk7tbqX2R"
    )]
    GetKeyReferences(KeysArgs),

    /// Whether any account names the key
    #[command(
        name = "is_public_key_registered",
        after_long_help = "Examples:\n  xxx wallet is_public_key_registered MBT6PF4JKb6YBFmTmLs8FbTsewUMmCMKP8hKB3UFCB58Tk7tbqX2R"
    )]
    IsPublicKeyRegistered(KeyArgs),
}

#[derive(Debug, Args)]
pub struct AccountArgs {
    /// The account's name or id, e.g. ai-payer or 1.2.12
    account_name_or_id: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct ListAccountsArgs {
    /// The name to start at, or the next one after it; "" starts at the beginning
    lowerbound: String,

    /// How many accounts at most (the node allows 1000)
    limit: u32,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct VestingBalancesArgs {
    /// An account's name or id, or the id of one vesting balance (1.13.N)
    account_name: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct AccountStorageArgs {
    /// The account's name or id
    account_name: String,

    /// The catalog of the account's stored map
    catalog: String,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct KeysArgs {
    /// Public keys: MBT…, or <IDENTITY>[:<ROLE>] for an identity's key (active without a role)
    #[arg(required = true, value_name = "KEY")]
    keys: Vec<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Debug, Args)]
pub struct KeyArgs {
    /// A public key: MBT…, or <IDENTITY>[:<ROLE>] for an identity's key (active without a role)
    public_key: String,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    read: ReadArgs,
}

impl Command {
    pub(super) fn format(&self) -> WalletFormat {
        let read = match self {
            Self::GetAccount(arguments)
            | Self::GetAccountId(arguments)
            | Self::GetAccountName(arguments)
            | Self::GetFullAccount(arguments)
            | Self::ListAccountBalances(arguments) => &arguments.read,
            Self::ListAccounts(arguments) => &arguments.read,
            Self::ListMyAccounts(read) => read,
            Self::GetVestingBalances(arguments) => &arguments.read,
            Self::GetAccountStorage(arguments) => &arguments.read,
            Self::GetKeyReferences(arguments) => &arguments.read,
            Self::IsPublicKeyRegistered(arguments) => &arguments.read,
        };

        read.output.format
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::GetAccount(arguments) => {
            let mut api = arguments.read.connect().await?;
            let account = accounts::get_account(&mut api, &arguments.account_name_or_id).await?;

            arguments.read.output.print(&account)
        }
        Command::GetAccountId(arguments) => {
            let mut api = arguments.read.connect().await?;
            let id = accounts::get_account_id(&mut api, &arguments.account_name_or_id).await?;

            arguments.read.output.print(&id)
        }
        Command::GetAccountName(arguments) => {
            let mut api = arguments.read.connect().await?;
            let name = accounts::get_account_name(&mut api, &arguments.account_name_or_id).await?;

            arguments.read.output.print(&name)
        }
        Command::GetFullAccount(arguments) => {
            let mut api = arguments.read.connect().await?;
            let full = accounts::get_full_account(&mut api, &arguments.account_name_or_id).await?;

            arguments.read.output.print(&full)
        }
        Command::ListAccounts(arguments) => {
            let mut api = arguments.read.connect().await?;
            let listed =
                accounts::list_accounts(&mut api, &arguments.lowerbound, arguments.limit).await?;

            arguments.read.output.print(&listed)
        }
        Command::ListAccountBalances(arguments) => {
            let mut api = arguments.read.connect().await?;
            let balances =
                accounts::list_account_balances(&mut api, &arguments.account_name_or_id).await?;

            arguments.read.output.print(&balances)
        }
        Command::ListMyAccounts(read) => {
            let mut api = read.connect().await?;
            let vaults_directory = xkeys_session::vaults::default_directory()?;
            let mine = accounts::list_my_accounts(&mut api, &vaults_directory).await?;

            read.output.print(&mine)
        }
        Command::GetVestingBalances(arguments) => {
            let mut api = arguments.read.connect().await?;
            let balances =
                accounts::get_vesting_balances(&mut api, &arguments.account_name).await?;

            arguments.read.output.print(&balances)
        }
        Command::GetAccountStorage(arguments) => {
            let network = arguments.read.network_arguments()?;
            let storage = accounts::get_account_storage(
                &network,
                &arguments.account_name,
                &arguments.catalog,
            )
            .await?;

            arguments.read.output.print(&storage)
        }
        Command::GetKeyReferences(arguments) => {
            let mut keys = Vec::new();
            for key in &arguments.keys {
                keys.push(chain_key(key, "active", &arguments.secrets).await?);
            }

            let mut api = arguments.read.connect().await?;
            let references = accounts::get_key_references(&mut api, &keys).await?;

            arguments.read.output.print(&references)
        }
        Command::IsPublicKeyRegistered(arguments) => {
            let key = chain_key(&arguments.public_key, "active", &arguments.secrets).await?;

            let mut api = arguments.read.connect().await?;
            let registered = accounts::is_public_key_registered(&mut api, &key).await?;

            arguments.read.output.print(&registered)
        }
    }
}
