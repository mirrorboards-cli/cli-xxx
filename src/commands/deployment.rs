//! `xxx deployment …`: the deployments of mirrorboard instances. The owner of a resource signs
//! or refuses what a deployment waits for from them; infra withdraws what nobody should sign any
//! more; whoever has the code follows a deployment live until it ends. The flows are
//! `mirrorboard_xxx_cli::{sign, withdraw, watch}`.

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrorboard_xxx_cli::output::OutputFormat;
use mirrorboard_xxx_cli::sign::{
    GivenDecision, SignOutcome, SignRequest, identities_that_sign, sign,
};
use mirrorboard_xxx_cli::watch::{DeploymentEnd, WatchOutcome, WatchRequest, watch};
use mirrorboard_xxx_cli::withdraw::{WithdrawRequest, withdraw};

use crate::identity::{ActingIdentityArgs, acting_line, find_acting_identity};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs};
use crate::secrets::VaultSecretArgs;
use crate::session::{CommandSessions, session_error};
use crate::terminal::{self, YesArgs};

pub const SIGN_EXAMPLES: &str = "Examples:
  xxx deployment sign xsystem.acta.network/7K2F-9QXM-AC5T
  xxx deployment sign xsystem.acta.network/7K2F-9QXM-AC5T --identity kacper-dela --watch
  xxx deployment sign xsystem.acta.network/7K2F-9QXM-AC5T --identity kacper-dela --yes --no-wait";

pub const WATCH_EXAMPLES: &str = "Examples:
  xxx deployment watch xsystem.acta.network/7K2F-9QXM-AC5T
  xxx deployment watch xsystem.acta.network/7K2F-9QXM-AC5T -o json";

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

    /// Follow a deployment live until it is done, refused or withdrawn
    #[command(after_long_help = WATCH_EXAMPLES)]
    Watch(WatchArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Sign(arguments) => arguments.output.format,
            Self::Refuse(arguments) => arguments.output.format,
            Self::Withdraw(arguments) => arguments.output.format,
            Self::Watch(arguments) => arguments.output.format,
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
        Command::Watch(arguments) => runtime.block_on(watch_deployment(arguments)),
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

/// Who signs: `--identity`, chosen at the terminal when it is not given, or every unlocked
/// identity with `--auto-sign-with-unlocked-identities` (the owner, 2026-11-28). The secret flags
/// open the vault of `--identity`, so they need it.
#[derive(Debug, Args)]
struct OwnerArgs {
    /// The identity that acts, by its name; xxx finds its vault on this computer
    ///
    /// Without it, a terminal asks which of the identities the deployment waits for signs.
    #[arg(long = "identity", value_name = "IDENTITY", help_heading = "Identity")]
    identity: Option<String>,

    /// Sign as every identity of this computer the deployment waits for, each named in the lines
    #[arg(long, conflicts_with = "identity", help_heading = "Identity")]
    auto_sign_with_unlocked_identities: bool,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

impl OwnerArgs {
    /// The identity that signs, with its vault; `None` for every unlocked one. Without a flag a
    /// terminal asks among the identities the deployment of `code` waits for, and no terminal is
    /// an answer needed.
    async fn chosen(&self, code: &str) -> Result<Option<(String, String)>, CommandError> {
        if self.auto_sign_with_unlocked_identities {
            if !self.secrets.given_sources().is_empty() {
                return Err(anyhow::anyhow!(
                    "a secret flag opens one vault: name the identity that signs with --identity"
                )
                .into());
            }
            eprintln!("as every identity of this computer the deployment waits for");

            return Ok(None);
        }

        let identity = match &self.identity {
            Some(identity) => identity.clone(),
            None => ask_who_signs(code).await?,
        };

        let acting = ActingIdentityArgs {
            identity,
            vault: self.vault.clone(),
        };
        let vaults_directory = xkeys_session::vaults::default_directory()?;
        let found = find_acting_identity(&acting, &vaults_directory)?;
        eprintln!("{}", acting_line(&found, None));

        Ok(Some((found.vault, found.identity.label)))
    }
}

/// The identity a person at the terminal chooses among those the deployment of `code` waits for.
async fn ask_who_signs(code: &str) -> Result<String, CommandError> {
    if !terminal::is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "name the identity that signs with --identity <IDENTITY>, or sign as every unlocked one with --auto-sign-with-unlocked-identities",
        ));
    }

    let waited_for = identities_that_sign(code).await?;
    if waited_for.is_empty() {
        return Err(anyhow::anyhow!(
            "nothing in this deployment waits for an identity of this computer"
        )
        .into());
    }

    let shown: Vec<String> = waited_for
        .iter()
        .map(|identity| format!("{} ({})", identity.identity, identity.vault))
        .collect();
    let chosen = terminal::choose("Sign as which identity?", &shown, "--identity")?;

    Ok(waited_for[chosen].identity.clone())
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

    /// After signing, follow the deployment until it is done, refused or withdrawn
    ///
    /// Shows every change on the way: who signed, who approved, how each run ended. It goes on
    /// without a terminal too, and over runs that end waiting for other owners' signatures. With
    /// -o json, one JSON object per line.
    #[arg(long, conflicts_with = "no_wait")]
    watch: bool,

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

    let following = Following {
        watch: arguments.watch,
    };

    run_signing(
        &arguments.code,
        &arguments.owner,
        &arguments.signing,
        decision,
        following,
        arguments.output.format,
    )
    .await
}

/// Whether a signing follows the deployment after its lists (`--watch`).
#[derive(Debug, Clone, Copy)]
struct Following {
    watch: bool,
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
    let following = Following { watch: false };

    run_signing(
        &arguments.code,
        &arguments.owner,
        &arguments.signing,
        GivenDecision::Refuse,
        following,
        arguments.output.format,
    )
    .await
}

async fn run_signing(
    code: &CodeArgs,
    owner: &OwnerArgs,
    signing: &SigningArgs,
    decision: GivenDecision,
    following: Following,
    format: Format,
) -> CommandResult {
    let request = SignRequest {
        code: code.code.clone(),
        identity: owner.chosen(&code.code).await?,
        decision,
        no_wait: signing.no_wait,
        watch: following.watch,
        parallel: signing.parallel,
        settle_unknown: signing.settle_unknown,
        output: output_format(format),
    };
    let sessions = CommandSessions {
        secrets: &owner.secrets,
    };

    let signed = sign(&request, &sessions).await.map_err(session_error)?;

    match signed {
        SignOutcome::Signed => Ok(Outcome::Done),
        SignOutcome::Watched(watched) => outcome_of_watch(watched),
    }
}

// xxx deployment watch

#[derive(Debug, Args)]
pub struct WatchArguments {
    #[command(flatten)]
    code: CodeArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn watch_deployment(arguments: &WatchArguments) -> CommandResult {
    let request = WatchRequest {
        code: arguments.code.code.clone(),
        output: output_format(arguments.output.format),
    };

    let watched = watch(&request).await?;

    outcome_of_watch(watched)
}

/// The exit of a followed deployment: 0 done, 1 refused, withdrawn or a failed run, 3 while it
/// still waits (Ctrl+C).
fn outcome_of_watch(watched: WatchOutcome) -> CommandResult {
    let end = match watched {
        WatchOutcome::StillWaiting => return Ok(Outcome::WaitingForOthers),
        WatchOutcome::Ended(end) => end,
    };

    match end {
        DeploymentEnd::Done => Ok(Outcome::Done),
        DeploymentEnd::Refused => Err(CommandError::new(
            ErrorCode::DeploymentRefused,
            "an owner refused a proposal of the deployment",
        )),
        DeploymentEnd::Withdrawn => Err(CommandError::new(
            ErrorCode::DeploymentWithdrawn,
            "infra withdrew what the deployment had left to sign",
        )),
        DeploymentEnd::RunFailed => Err(CommandError::new(
            ErrorCode::RunFailed,
            "the deployment's run failed",
        )),
    }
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
