//! `xxx company …`: company accounts, whose owner and active authorities are their members with
//! weights. `create` founds one through an XSystem, whose registrar pays; the founder is the
//! identity that acts and must sign alone. `update` changes the weights and the threshold,
//! signed by a member who signs alone. The flows are `mirrornet_xxx_cli` (in xx:
//! `wallet create_company_account`, `update_company_account`, NX-2).

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrornet_xxx_cli::create_company_account::{self, CreateCompanyAccountArguments};
use mirrornet_xxx_cli::update_company_account::{self, UpdateCompanyAccountArguments};

use super::account::{identity_path, read_options};
use crate::identity::ActingIdentityArgs;
use crate::network::NetworkArgs;
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs};
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;
use crate::terminal::YesArgs;

pub const CREATE_EXAMPLES: &str = "Examples:
  xxx company create ai-company-2 --identity ai-payer --xsystem xsystem.acta.network --member ai-payer=60 --member ai-payee=40 --threshold 50
  xxx company create ai-company-2 --identity ai-payer --xsystem xsystem.acta.network --member ai-payer=100 --threshold 100 --preview";

pub const UPDATE_EXAMPLES: &str = "Examples:
  xxx company update ai-company-1 --identity ai-payer --member ai-payer=50 --member ai-payee=50 --threshold 50 --preview";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Found a company account through an XSystem, with its members and their weights
    #[command(after_long_help = CREATE_EXAMPLES)]
    Create(CreateArguments),

    /// Change the weights of a company's members and the threshold
    #[command(after_long_help = UPDATE_EXAMPLES)]
    Update(UpdateArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Create(arguments) => arguments.output.format,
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
        Command::Update(arguments) => runtime.block_on(run_update(arguments)),
    }
}

/// The members of both authorities and the weight they need.
#[derive(Debug, Args)]
pub struct WeightsArgs {
    /// A member account and its weight, e.g. ai-payer=60; once per member, up to ten
    #[arg(long = "member", value_name = "ACCOUNT=WEIGHT", required = true)]
    members: Vec<String>,

    /// The weight both authorities need
    #[arg(long, value_name = "N")]
    threshold: u32,
}

// xxx company create

#[derive(Debug, Args)]
pub struct CreateArguments {
    /// The company account's name, 3 to 40 lowercase letters, digits and hyphens
    #[arg(value_name = "NAME")]
    name: String,

    // The founder is the identity that acts: a member whose weight alone meets the threshold. A
    // founder has up to five company accounts in an XSystem.
    #[command(flatten)]
    founder: ActingIdentityArgs,

    /// The XSystem whose registrar pays, e.g. xsystem.acta.network
    #[arg(long, value_name = "HOST")]
    xsystem: String,

    #[command(flatten)]
    weights: WeightsArgs,

    /// Show what would change, and change nothing
    ///
    /// Checks the members on the chain, that the founder signs alone and that the threshold can
    /// be met, and shows the authorities.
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
    let founder = identity_path(
        &arguments.founder.identity,
        arguments.founder.vault.as_deref(),
    )?;
    let xsystem = arguments.xsystem.trim_start_matches("https://");

    let request = CreateCompanyAccountArguments {
        name: arguments.name.clone(),
        founder,
        members: arguments.weights.members.clone(),
        threshold: arguments.weights.threshold,
        registrar: format!("https://{xsystem}"),
        preview: arguments.preview,
        read: read_options(&arguments.network, &arguments.output)?,
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    create_company_account::create_company_account(request, &sessions).await?;

    Ok(Outcome::Done)
}

// xxx company update

#[derive(Debug, Args)]
pub struct UpdateArguments {
    /// The company account, by its name or id
    #[arg(value_name = "ACCOUNT")]
    account: String,

    // The member that signs for the company: its weight alone meets the threshold now.
    #[command(flatten)]
    identity: ActingIdentityArgs,

    // The new weights, once for each member the company has now.
    #[command(flatten)]
    weights: WeightsArgs,

    #[command(flatten)]
    yes: YesArgs,

    /// Show what would change, and change nothing
    ///
    /// Shows the authorities before and after.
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
    let signer = identity_path(
        &arguments.identity.identity,
        arguments.identity.vault.as_deref(),
    )?;

    let request = UpdateCompanyAccountArguments {
        account: arguments.account.clone(),
        identity: signer,
        members: arguments.weights.members.clone(),
        threshold: arguments.weights.threshold,
        yes: arguments.yes.yes,
        preview: arguments.preview,
        read: read_options(&arguments.network, &arguments.output)?,
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    update_company_account::update_company_account(request, &sessions).await?;

    Ok(Outcome::Done)
}
