//! `xxx identity …`: identities, keys under a name in a vault. `list` reads the vaults' catalogs
//! without a password; `create` makes an identity through the flows of xkeys
//! (`xkeys_xxx_cli::identity`).

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use xkeys_xxx_cli::identity::{MadeBy, MadeIdentity, make_identity};
use xkeys_xxx_cli::opening::{OpenRequest, open};
use xkeys_xxx_cli::{Vault, Vaults};

use crate::commands::vault::opening_error;
use crate::identity::{VaultCatalog, read_catalogs};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::VaultSecretArgs;
use crate::terminal;

pub const LIST_EXAMPLES: &str = "Examples:
  xxx identity list
  xxx identity list --vault work -o json";

pub const CREATE_EXAMPLES: &str = "Examples:
  xxx identity create deployer
  xxx identity create deployer --vault devops";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The identities of the vaults on this computer, read without a password
    #[command(after_long_help = LIST_EXAMPLES)]
    List(ListArguments),

    /// Make an identity in a vault, on no chain yet
    #[command(after_long_help = CREATE_EXAMPLES)]
    Create(CreateArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::List(arguments) => match arguments.format {
                ListFormat::Json => Format::Json,
                ListFormat::Text | ListFormat::Name => Format::Text,
            },
            Self::Create(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    match command {
        Command::List(arguments) => list(arguments),
        Command::Create(arguments) => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .context("cannot start the async runtime")?;

            runtime.block_on(create(arguments))
        }
    }
}

// xxx identity list

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum ListFormat {
    /// One line per identity
    #[default]
    Text,
    /// One JSON object on standard output
    Json,
    /// The identities' names, one per line
    Name,
}

#[derive(Debug, Args)]
pub struct ListArguments {
    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = ListFormat::Text,
        help_heading = "Output"
    )]
    format: ListFormat,
}

#[derive(Debug, Serialize)]
struct ListedIdentity {
    name: String,
    vault: String,
    default: bool,
    /// `1.2.N` of each account, with the chain id and the account's name.
    accounts: Vec<ListedAccount>,
}

#[derive(Debug, Serialize)]
struct ListedAccount {
    network: String,
    account_id: String,
    name: String,
}

#[derive(Debug, Serialize)]
struct IdentityList {
    identities: Vec<ListedIdentity>,
    /// Vaults never opened on this computer: their identities are unknown.
    vaults_unknown: Vec<String>,
}

fn list(arguments: &ListArguments) -> CommandResult {
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let catalogs = read_catalogs(&vaults_directory)?;
    let catalogs = only_the_vault(catalogs, arguments.vault.as_deref())?;

    let mut identities = Vec::new();
    let mut vaults_unknown = Vec::new();
    for vault_catalog in catalogs {
        let Some(catalog) = vault_catalog.catalog else {
            vaults_unknown.push(vault_catalog.vault);
            continue;
        };

        for identity in catalog.identities {
            let accounts = identity
                .accounts
                .into_iter()
                .map(|account| ListedAccount {
                    network: account.network,
                    account_id: account.account_id,
                    name: account.name,
                })
                .collect();

            identities.push(ListedIdentity {
                name: identity.label,
                vault: vault_catalog.vault.clone(),
                default: identity.default,
                accounts,
            });
        }
    }

    let listed = IdentityList {
        identities,
        vaults_unknown,
    };
    match arguments.format {
        ListFormat::Json => print_json(&listed)?,
        ListFormat::Name => {
            for identity in &listed.identities {
                println!("{}", identity.name);
            }
        }
        ListFormat::Text => print_lines(&listed),
    }

    Ok(Outcome::Done)
}

/// The catalogs of every vault, or of the vault `vault` alone, which must be on this computer.
fn only_the_vault(
    catalogs: Vec<VaultCatalog>,
    vault: Option<&str>,
) -> Result<Vec<VaultCatalog>, CommandError> {
    let Some(vault) = vault else {
        return Ok(catalogs);
    };

    let chosen: Vec<VaultCatalog> = catalogs
        .into_iter()
        .filter(|catalog| catalog.vault == vault)
        .collect();
    if chosen.is_empty() {
        return Err(CommandError::new(
            ErrorCode::VaultNotFound,
            format!("there is no vault {vault} on this computer"),
        ));
    }

    Ok(chosen)
}

fn print_lines(listed: &IdentityList) {
    let mut rows = vec![[
        "IDENTITY".to_owned(),
        "VAULT".to_owned(),
        "ACCOUNTS".to_owned(),
    ]];
    for identity in &listed.identities {
        let accounts: Vec<String> = identity
            .accounts
            .iter()
            .map(|account| format!("{} {}", account.account_id, account.name))
            .collect();
        let accounts = match accounts.is_empty() {
            true => "on no chain".to_owned(),
            false => accounts.join(", "),
        };
        let name = match identity.default {
            true => format!("{} (default)", identity.name),
            false => identity.name.clone(),
        };

        rows.push([name, identity.vault.clone(), accounts]);
    }

    let widths: Vec<usize> = (0..3)
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    for row in &rows {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect();
        println!("{}", cells.join("  ").trim_end());
    }

    if !listed.vaults_unknown.is_empty() {
        eprintln!(
            "the identities of {} are unknown until they are opened here once",
            listed.vaults_unknown.join(", ")
        );
    }
}

// xxx identity create

#[derive(Debug, Args)]
pub struct CreateArguments {
    /// The identity's name: 3 to 63 lowercase letters, digits and hyphens, starting with a letter
    #[arg(value_name = "NAME")]
    name: String,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn create(arguments: &CreateArguments) -> CommandResult {
    arguments.secrets.check_one_at_most()?;

    let vaults = Vaults::default_location()?;
    let vault = chosen_vault(&vaults, arguments.vault.as_deref())?;
    let home = vaults.named(&vault)?;

    // Read before the change: a secret of standard input is read once, at the start.
    let given = arguments.secrets.read_given()?;

    let name = &arguments.name;
    let open_locked = |vault: &mut Vault| {
        let request = OpenRequest {
            vault: &home.name,
            with: None,
            given,
            at_terminal: terminal::is_interactive(),
        };

        open(vault, request).map(drop)
    };

    let made = make_identity(&home, name, open_locked)
        .await
        .map_err(opening_error)?;

    match arguments.output.format {
        Format::Json => print_json(&made)?,
        Format::Text => print_made(&made),
    }

    Ok(Outcome::Done)
}

/// `--vault`, else the only vault here, else the one the person chooses at a terminal.
fn chosen_vault(vaults: &Vaults, vault: Option<&str>) -> Result<String, CommandError> {
    let mut here = vaults.names()?;
    here.sort();

    if let Some(vault) = vault {
        if !here.iter().any(|name| name == vault) {
            return Err(CommandError::new(
                ErrorCode::VaultNotFound,
                format!("there is no vault {vault} on this computer"),
            ));
        }

        return Ok(vault.to_owned());
    }

    match here.len() {
        0 => Err(CommandError::new(
            ErrorCode::VaultNotFound,
            "there is no vault on this computer",
        )),
        1 => Ok(here.remove(0)),
        _ if !terminal::is_interactive() => Err(CommandError::new(
            ErrorCode::VaultAmbiguous,
            format!(
                "there are the vaults {}; name one with --vault <VAULT>",
                here.join(", ")
            ),
        )),
        _ => {
            let chosen = terminal::choose("Which vault?", &here, "--vault <VAULT>")?;

            Ok(here.remove(chosen))
        }
    }
}

fn print_made(made: &MadeIdentity) {
    let vault = &made.vault;
    let default = match made.default {
        true => format!(" (the default identity of {vault})"),
        false => String::new(),
    };
    println!("{}: made in {vault}, on no chain{default}", made.identity);

    let Some(place) = &made.place else {
        return;
    };
    let line = match (made.waiting, made.made_by) {
        (true, _) => format!("{vault}: the change waits for {place}"),
        (false, MadeBy::Session) => format!("{vault}: its session sends the change to {place}"),
        (false, MadeBy::ThisCommand) => format!("{vault}: the change went to {place}"),
    };
    eprintln!("{line}");
}
