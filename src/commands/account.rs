//! `xxx account …`: the chain accounts of identities. `create` makes the account of an identity
//! (and the identity, when it does not exist yet), paid by a registrar identity or an XSystem;
//! `link` binds an identity to an account that exists; `update` replaces the account's keys. The
//! flows are `mirrornet_xxx_cli` (in xx: `wallet create_account`, `link_identity`,
//! `update_account_keys`, NX-2).

use anyhow::Context;
use clap::{ArgGroup, Args, Subcommand};
use mirrornet_xxx_cli::account_writes::{self, UpdateAccountKeysArguments};
use mirrornet_xxx_cli::create_account::{self, CreateAccountArguments};
use mirrornet_xxx_cli::identity_accounts::{self, LinkIdentityArguments};
use mirrornet_xxx_cli::node::NetworkArguments;
use mirrornet_xxx_cli::output::Format as ChainFormat;
use mirrornet_xxx_cli::read_options::ReadOptions;
use mirrornet_xxx_cli::write::WriteOptions;

use crate::identity::{ActingIdentityArgs, find_acting_identity};
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs};
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;

pub const CREATE_EXAMPLES: &str = "Examples:
  xxx account create ai-new --registrar ai-registrar --vault accounts-ai
  xxx account create ai-firm-trial-1 --vault accounts-ai --xsystem xsystem.acta.network --fund 1
  xxx account create ai-new --registrar ai-registrar --vault accounts-ai --preview";

pub const LINK_EXAMPLES: &str = "Examples:
  xxx account link ai-payer --identity ai-payer";

pub const UPDATE_EXAMPLES: &str = "Examples:
  xxx account update ai-payer --memo-key ai-payer --identity ai-payer
  xxx account update 1.2.12 --active-key MBT6Kx… --identity ai-payer --preview";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Make the chain account of an identity, with the identity's keys and name
    #[command(after_long_help = CREATE_EXAMPLES)]
    Create(CreateArguments),

    /// Bind an identity to an account that exists and holds the identity's keys
    #[command(after_long_help = LINK_EXAMPLES)]
    Link(LinkArguments),

    /// Replace the owner, active or memo key of an account
    #[command(after_long_help = UPDATE_EXAMPLES)]
    Update(UpdateArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Create(arguments) => arguments.output.format,
            Self::Link(arguments) => arguments.output.format,
            Self::Update(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Create(arguments) => runtime.block_on(run_create(arguments)),
        Command::Link(arguments) => runtime.block_on(run_link(arguments)),
        Command::Update(arguments) => runtime.block_on(run_update(arguments)),
    }
}

/// The network and the format, as the flows of the chain take them.
pub fn read_options(
    network: &NetworkArgs,
    output: &OutputArgs,
) -> Result<ReadOptions, CommandError> {
    let found = find_network(&network.network, &networks_file()?)?;
    let format = match output.format {
        Format::Text => ChainFormat::Fields,
        Format::Json => ChainFormat::Json,
    };

    Ok(ReadOptions {
        network: NetworkArguments {
            network: network.network.clone(),
            description: found.as_runtime_network(),
        },
        format,
    })
}

/// `<VAULT>/<IDENTITY>` of an identity named by its name, found in the vaults' catalogs.
pub fn identity_path(name: &str, vault: Option<&str>) -> Result<String, CommandError> {
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let named = ActingIdentityArgs {
        identity: name.to_owned(),
        vault: vault.map(str::to_owned),
    };
    let found = find_acting_identity(&named, &vaults_directory)?;

    Ok(format!("{}/{}", found.vault, found.identity.label))
}

/// A key as `account update` takes it: `MBT…` as it is, or an identity's name, whose key of the
/// role the flow reads from its vault.
fn key_argument(key: Option<&str>, vault: Option<&str>) -> Result<Option<String>, CommandError> {
    let Some(key) = key else {
        return Ok(None);
    };

    let is_chain_key = key.starts_with("MBT");
    if is_chain_key {
        return Ok(Some(key.to_owned()));
    }

    Ok(Some(identity_path(key, vault)?))
}

// xxx account create

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("payer").required(true).args(["registrar", "xsystem"])))]
pub struct CreateArguments {
    /// The identity that becomes the account, by its name; the account gets its name and keys
    ///
    /// An identity that does not exist yet is made first, in the vault --vault names.
    #[arg(value_name = "NAME")]
    name: String,

    /// The vault, when more than one vault on this computer could be meant
    ///
    /// A new identity is made in this vault.
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    /// The registrar identity that pays and signs, by its name: a lifetime member
    #[arg(long, value_name = "IDENTITY")]
    registrar: Option<String>,

    /// The XSystem whose registrar pays, e.g. xsystem.acta.network; it pays only for names with
    /// a digit or a hyphen
    #[arg(long, value_name = "HOST")]
    xsystem: Option<String>,

    /// After the registration, this many MBT (e.g. 1 or 0.5) for the new account, from the
    /// registrar
    #[arg(long, value_name = "AMOUNT")]
    fund: Option<String>,

    /// Show what would change, and change nothing
    ///
    /// A new identity is not made, so its keys show as placeholders.
    #[arg(long)]
    preview: bool,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_create(arguments: &CreateArguments) -> CommandResult {
    let identity = identity_to_create(&arguments.name, arguments.vault.as_deref())?;
    let registrar = match (&arguments.registrar, &arguments.xsystem) {
        (Some(registrar), _) => identity_path(registrar, None)?,
        (None, Some(xsystem)) => format!("https://{}", xsystem.trim_start_matches("https://")),
        (None, None) => {
            return Err(anyhow::anyhow!("name who pays: --registrar or --xsystem").into());
        }
    };

    let request = CreateAccountArguments {
        identity,
        registrar,
        fund: arguments.fund.clone(),
        preview: arguments.preview,
        read: read_options(&arguments.network, &arguments.output)?,
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    create_account::create_account(request, &sessions).await?;

    Ok(Outcome::Done)
}

/// The identity that becomes the account: found in the catalogs, or a new one in `--vault`.
fn identity_to_create(name: &str, vault: Option<&str>) -> Result<String, CommandError> {
    let found = identity_path(name, vault);

    match found {
        Ok(path) => Ok(path),
        Err(error) if error.code == ErrorCode::IdentityNotFound => match vault {
            Some(vault) => Ok(format!("{vault}/{name}")),
            None => Err(CommandError::new(
                ErrorCode::IdentityNotFound,
                format!(
                    "the identity {name} is in no vault here; name the vault to make it in with \
                     --vault <VAULT>"
                ),
            )),
        },
        Err(error) => Err(error),
    }
}

// xxx account link

#[derive(Debug, Args)]
pub struct LinkArguments {
    /// The account that exists, by its name or id; it must hold the identity's owner and active
    /// keys
    #[arg(value_name = "ACCOUNT")]
    account: String,

    #[command(flatten)]
    identity: ActingIdentityArgs,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_link(arguments: &LinkArguments) -> CommandResult {
    let identity = identity_path(
        &arguments.identity.identity,
        arguments.identity.vault.as_deref(),
    )?;
    let request = LinkIdentityArguments {
        identity,
        account: arguments.account.clone(),
        read: read_options(&arguments.network, &arguments.output)?,
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    identity_accounts::link_identity(request, &sessions).await?;

    Ok(Outcome::Done)
}

// xxx account update

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("keys").required(true).multiple(true).args(["owner_key", "active_key", "memo_key"])))]
pub struct UpdateArguments {
    /// The account whose keys change, by its name or id
    #[arg(value_name = "ACCOUNT")]
    account: String,

    /// The new owner key: MBT…, or an identity's name for its owner key; the identity signs with
    /// its owner key
    ///
    /// A wrong key locks the account out for good: nobody else can change the owner.
    #[arg(long, value_name = "KEY")]
    owner_key: Option<String>,

    /// The new active key: MBT…, or an identity's name for its active key
    ///
    /// A wrong key takes away the account's funds and votes until the owner key repairs it.
    #[arg(long, value_name = "KEY")]
    active_key: Option<String>,

    /// The new memo key: MBT…, or an identity's name for its memo key
    ///
    /// Memos sent to the account earlier can then be read only with the old key.
    #[arg(long, value_name = "KEY")]
    memo_key: Option<String>,

    #[command(flatten)]
    identity: ActingIdentityArgs,

    /// Show what would change, and change nothing
    #[arg(long)]
    preview: bool,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_update(arguments: &UpdateArguments) -> CommandResult {
    let vault = arguments.identity.vault.as_deref();
    let signer = identity_path(&arguments.identity.identity, vault)?;
    let request = UpdateAccountKeysArguments {
        account: arguments.account.clone(),
        owner: key_argument(arguments.owner_key.as_deref(), vault)?,
        active: key_argument(arguments.active_key.as_deref(), vault)?,
        memo: key_argument(arguments.memo_key.as_deref(), vault)?,
        write: WriteOptions {
            identity: signer,
            preview: arguments.preview,
            read: read_options(&arguments.network, &arguments.output)?,
        },
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    account_writes::update_account_keys(request, &sessions).await?;

    Ok(Outcome::Done)
}
