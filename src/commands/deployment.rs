//! `xxx deployment …`: the deployments of mirrorboard instances. The owner of a resource signs
//! or refuses what a deployment waits for from them; infra withdraws what nobody should sign any
//! more. The flows are `mirrorboard_xxx_cli::{sign, withdraw}`.

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrorboard_xxx_cli::output::OutputFormat;
use mirrorboard_xxx_cli::sign::{GivenDecision, SignRequest, sign};
use mirrorboard_xxx_cli::vault_sessions::VaultSessions;
use mirrorboard_xxx_cli::withdraw::{WithdrawRequest, withdraw};

use crate::identity::{ActingIdentityArgs, acting_line, find_acting_identity};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::{Format, OutputArgs};
use crate::secrets::VaultSecretArgs;
use crate::session::{command_session, lock_again, session_error};
use crate::terminal::YesArgs;

pub const SIGN_EXAMPLES: &str = "Examples:
  xxx deployment sign xsystem.acta.network/7K2F-9QXM-AC5T
  xxx deployment sign xsystem.acta.network/7K2F-9QXM-AC5T --identity kacper-dela --yes --no-wait";

pub const REFUSE_EXAMPLES: &str = "Examples:
  xxx deployment refuse xsystem.acta.network/7K2F-9QXM-AC5T
  xxx deployment refuse xsystem.acta.network/7K2F-9QXM-AC5T --identity kacper-dela";

pub const WITHDRAW_EXAMPLES: &str = "Examples:
  xxx deployment withdraw xsystem.acta.network/7K2F-9QXM-AC5T --identity infra
  xxx deployment withdraw xsystem.acta.network/7K2F-9QXM-AC5T --identity infra --approved --yes";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Sign what a deployment waits for from the accounts of this computer
    #[command(after_long_help = SIGN_EXAMPLES)]
    Sign(SignArguments),

    /// Refuse what a deployment waits for from the accounts of this computer
    #[command(after_long_help = REFUSE_EXAMPLES)]
    Refuse(RefuseArguments),

    /// Withdraw the open proposals of a deployment, as the infra that opened it
    #[command(after_long_help = WITHDRAW_EXAMPLES)]
    Withdraw(WithdrawArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Sign(arguments) => arguments.output.format,
            Self::Refuse(arguments) => arguments.output.format,
            Self::Withdraw(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    // One thread: the provider's code that signing runs is not `Send`.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Sign(arguments) => runtime.block_on(sign_deployment(arguments)),
        Command::Refuse(arguments) => runtime.block_on(refuse_deployment(arguments)),
        Command::Withdraw(arguments) => runtime.block_on(withdraw_proposals(arguments)),
    }
}

/// The vault sessions of a command: the running session, else one for this command only, opened
/// with the secret flags and locked when the flow is done with it.
struct CommandSessions<'a> {
    secrets: &'a VaultSecretArgs,
}

impl VaultSessions for CommandSessions<'_> {
    async fn open(&self, vault: &str) -> anyhow::Result<bool> {
        let (_client, opened) = command_session(vault, self.secrets)
            .await
            .map_err(|error| anyhow::anyhow!(error.message))?;

        Ok(opened.started_here())
    }

    async fn lock(&self, vault: &str) {
        lock_again(vault).await;
    }
}

fn output_format(format: Format) -> OutputFormat {
    match format {
        Format::Text => OutputFormat::Text,
        Format::Json => OutputFormat::Json,
    }
}

/// The signing code, `<HOST>/<CODE>`, the deployment printed.
#[derive(Debug, Args)]
struct CodeArgs {
    /// The signing code the deployment printed, <HOST>/<CODE>, e.g.
    /// xsystem.acta.network/7K2F-9QXM-AC5T; case and dashes do not matter
    #[arg(value_name = "CODE")]
    code: String,
}

/// Only as this identity, when given; the secret flags open its vault, so they need it.
#[derive(Debug, Args)]
struct OwnerArgs {
    /// The identity that acts, by its name; xxx finds its vault on this computer
    ///
    /// Without it, every identity of the vaults on this computer signs what it may.
    #[arg(long = "identity", value_name = "IDENTITY", help_heading = "Identity")]
    identity: Option<String>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

impl OwnerArgs {
    /// The identity named, with its vault; the secret flags only with it.
    fn only(&self) -> Result<Option<(String, String)>, CommandError> {
        let Some(identity) = &self.identity else {
            if !self.secrets.given_sources().is_empty() {
                return Err(anyhow::anyhow!(
                    "a secret flag opens one vault: name the identity that signs with --identity"
                )
                .into());
            }

            return Ok(None);
        };

        let acting = ActingIdentityArgs {
            identity: identity.clone(),
            vault: self.vault.clone(),
        };
        let vaults_directory = xkeys_session::vaults::default_directory()?;
        let found = find_acting_identity(&acting, &vaults_directory)?;
        eprintln!("{}", acting_line(&found, None));

        Ok(Some((found.vault, found.identity.label)))
    }
}

/// How many proposals go at once, and what the chain settles.
#[derive(Debug, Args)]
struct SigningArgs {
    /// End after this list; do not wait for further signatures
    #[arg(long)]
    no_wait: bool,

    /// How many proposals of a list are carried out at once; each waits about a block
    #[arg(long, value_name = "N", default_value_t = 50, value_parser = clap::value_parser!(u16).range(1..))]
    parallel: u16,

    /// Settle the proposals approved earlier whose outcome is unknown here by what the chain shows
    #[arg(long)]
    settle_unknown: bool,
}

// xxx deployment sign

#[derive(Debug, Args)]
pub struct SignArguments {
    #[command(flatten)]
    code: CodeArgs,

    #[command(flatten)]
    owner: OwnerArgs,

    #[command(flatten)]
    signing: SigningArgs,

    /// Sign the list without asking (needed without a terminal)
    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn sign_deployment(arguments: &SignArguments) -> CommandResult {
    let decision = match arguments.yes.yes {
        true => GivenDecision::Sign,
        false => GivenDecision::None,
    };

    run_signing(
        &arguments.code,
        &arguments.owner,
        &arguments.signing,
        decision,
        arguments.output.format,
    )
    .await
}

// xxx deployment refuse

#[derive(Debug, Args)]
pub struct RefuseArguments {
    #[command(flatten)]
    code: CodeArgs,

    #[command(flatten)]
    owner: OwnerArgs,

    #[command(flatten)]
    signing: SigningArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn refuse_deployment(arguments: &RefuseArguments) -> CommandResult {
    run_signing(
        &arguments.code,
        &arguments.owner,
        &arguments.signing,
        GivenDecision::Refuse,
        arguments.output.format,
    )
    .await
}

async fn run_signing(
    code: &CodeArgs,
    owner: &OwnerArgs,
    signing: &SigningArgs,
    decision: GivenDecision,
    format: Format,
) -> CommandResult {
    let request = SignRequest {
        code: code.code.clone(),
        identity: owner.only()?,
        decision,
        no_wait: signing.no_wait,
        parallel: signing.parallel,
        settle_unknown: signing.settle_unknown,
        output: output_format(format),
    };
    let sessions = CommandSessions {
        secrets: &owner.secrets,
    };

    sign(&request, &sessions).await.map_err(session_error)?;

    Ok(Outcome::Done)
}

// xxx deployment withdraw

#[derive(Debug, Args)]
pub struct WithdrawArguments {
    #[command(flatten)]
    code: CodeArgs,

    /// Infra's identity, the one that opened the deployment: only it withdraws in it
    #[command(flatten)]
    identity: ActingIdentityArgs,

    /// Withdraw the approved proposals too; their owners may be carrying them out now
    #[arg(long)]
    approved: bool,

    /// Withdraw the list without asking (needed without a terminal)
    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn withdraw_proposals(arguments: &WithdrawArguments) -> CommandResult {
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let infra = find_acting_identity(&arguments.identity, &vaults_directory)?;
    eprintln!("{}", acting_line(&infra, None));

    let request = WithdrawRequest {
        code: arguments.code.code.clone(),
        vault: infra.vault.clone(),
        identity: infra.identity.label.clone(),
        approved: arguments.approved,
        yes: arguments.yes.yes,
        output: output_format(arguments.output.format),
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    withdraw(&request, &sessions).await.map_err(session_error)?;

    Ok(Outcome::Done)
}
