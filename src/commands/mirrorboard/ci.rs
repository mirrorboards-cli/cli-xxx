//! `xxx mirrorboard ci create [PATH] --identity <IDENTITY> --xsystem <HOST>`: sets an instance up
//! to deploy from GitHub Actions. It makes the CI vault and its identity's account, gives that
//! identity a slot of the stack's passphrase, sets the repository's two secrets, writes the
//! workflow, and opens a pull request. In xx: `mirrorboard github`.
//!
//! The steps around the vault, the account and the slot are xxx's own flows: the vault as
//! `vault create` makes it, the account as `account create --xsystem` makes it (this program run
//! again, so that its result stays off this command's output), the slot sealed in the sessions of
//! both vaults. What only this command does is `mirrorboard_xxx_cli::ci_setup`.
//!
//! Two vaults take part. The secret flags open the CI vault: they give its new local password,
//! and open it for this command when it is locked. The vault of `--identity` signs only the
//! slot: its session runs already, or it opens at the terminal.

use std::path::PathBuf;
use std::process::Stdio;

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrorboard_xxx_cli::ci_setup::{self, Found, Setup, SetupRequest, SlotStep, Steps};
use mirrorboard_xxx_cli::instance::{self, SlotHolder};
use mirrorboard_xxx_cli::tools::Pulumi;
use mirrorboards_xstacks::xkeys_slot::VaultIdentity;
use serde::Serialize;
use serde_json::Value;
use xkeys_session::Client;
use xkeys_xxx_cli::create::{Choices, CreateRequest, NewLocalGuard, NewPlace, create};
use zeroize::Zeroizing;

use crate::commands::vault::vaults;
use crate::identity::{ActingIdentityArgs, acting_line, find_acting_identity};
use crate::network::NetworkArgs;
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::{
    LocalPasswordArgs, PinArgs, RecoveryCodeArgs, SecretSource, VaultSecretArgs,
    keep_in_private_file, read_secret,
};
use crate::session::{self, OpenedForCommand, command_session, end_command_session};
use crate::terminal;

pub const CREATE_EXAMPLES: &str = "Examples:
  xxx mirrorboard ci create . --identity deployer --xsystem xsystem.acta.network --sync-file ~/credentials/ci-acta-network
  xxx mirrorboard ci create . --identity deployer --xsystem xsystem.acta.network --preview
  xxx mirrorboard ci create . --identity deployer --xsystem xsystem.acta.network --ci-vault ci-trial --ci-identity trial-ci --sync-file ./ci --local-password-file ~/.config/ci-trial.password";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Set an instance up to deploy from GitHub Actions: a CI identity with an account, its slot
    /// of the stack's passphrase, the repository's secrets and the workflow, in a pull request
    ///
    /// --identity names whose slot opens the stack's passphrase here: it seals the CI identity's
    /// slot, and a stack still to be made gets a spare slot of it. The secret flags open the CI
    /// vault: they give its new local password, and open it for this command when it is locked.
    /// The vault of --identity runs already, or opens at the terminal.
    #[command(after_long_help = CREATE_EXAMPLES)]
    Create(CreateArguments),
}

impl Command {
    pub(super) fn output_format(&self) -> Format {
        match self {
            Self::Create(arguments) => arguments.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::Create(arguments) => create_ci(arguments).await,
    }
}

#[derive(Debug, Args)]
pub struct CreateArguments {
    /// The instance's program directory (Pulumi.yaml); without it, the current directory
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,

    // Whose slot opens the stack's passphrase here: it seals the CI identity's slot, and a stack
    // still to be made gets a spare slot of it.
    #[command(flatten)]
    identity: ActingIdentityArgs,

    /// The XSystem whose registrar pays for the CI account, e.g. xsystem.acta.network
    #[arg(long, value_name = "HOST")]
    xsystem: String,

    /// The instance's repository on GitHub; without it, the repository of PATH's origin
    #[arg(long, value_name = "OWNER/REPO")]
    repo: Option<String>,

    /// The CI vault, which goes into the repository's secret INFRA_VAULT; without it,
    /// ci-<instance>
    #[arg(long, value_name = "VAULT", help_heading = "CI identity")]
    ci_vault: Option<String>,

    /// The CI identity and its account; without it, <instance>-ci, whose name has a hyphen, so
    /// the XSystem's registrar pays for it
    #[arg(long, value_name = "NAME", help_heading = "CI identity")]
    ci_identity: Option<String>,

    /// The file the new CI vault syncs into, <VAULT>.xkeys, or a folder for it; needed only when
    /// the CI vault is made
    #[arg(long, value_name = "PATH", help_heading = "CI identity")]
    sync_file: Option<PathBuf>,

    /// The stack; without it, the only Pulumi.<stack>.yaml there
    #[arg(long, value_name = "NAME")]
    stack: Option<String>,

    /// Show what would change, and change nothing
    ///
    /// Shows what would be made, set and written; makes, sets and writes nothing.
    #[arg(long)]
    preview: bool,

    #[command(flatten)]
    network: NetworkArgs,

    // The local password of the CI vault: the new vault's, and the one that opens it here.
    #[command(flatten)]
    local_password: LocalPasswordArgs,

    #[command(flatten)]
    output: OutputArgs,
}

/// What the command did, or with `--preview` would do.
#[derive(Debug, Serialize)]
struct CiCreated {
    repository: String,
    ci: String,
    /// A line per step: `+` done (or to do), `·` there already.
    plan: Vec<String>,
    /// What `account create` answered, when the account was made.
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<Value>,
    pull_request: Option<String>,
    preview: bool,
}

async fn create_ci(arguments: &CreateArguments) -> CommandResult {
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let spare = find_acting_identity(&arguments.identity, &vaults_directory)?;
    eprintln!("{}", acting_line(&spare, None));

    let directory = match &arguments.path {
        Some(path) => path.clone(),
        None => std::env::current_dir().context("the current directory is unreadable")?,
    };
    let request = SetupRequest {
        directory,
        stack: arguments.stack.clone(),
        repository: arguments.repo.clone(),
        spare: VaultIdentity::new(&spare.vault, &spare.identity.label)?,
        ci_vault: arguments.ci_vault.clone(),
        ci_identity: arguments.ci_identity.clone(),
    };
    let setup = ci_setup::find_setup(request)?;

    let found = ci_setup::look(&setup)?;
    ci_setup::check_what_can_be_done(&setup, &found, arguments.sync_file.as_deref())?;
    let steps = Steps::of(&found);
    let plan = ci_setup::plan_lines(&setup, &found, &steps);

    if arguments.preview {
        let previewed = CiCreated {
            repository: setup.repository.clone(),
            ci: setup.ci.to_string(),
            plan,
            account: None,
            pull_request: None,
            preview: true,
        };

        return show(&previewed, arguments.output.format);
    }

    for line in &plan {
        eprintln!("{line}");
    }
    check_the_spare_vault_opens(&setup, &steps).await?;

    let created = set_up(arguments, &setup, &found, &steps).await?;
    let done = CiCreated { plan, ..created };

    show(&done, arguments.output.format)
}

/// The vault of `--identity` signs the slot: its session runs, or a person opens it at the
/// terminal. Refused before anything is made.
async fn check_the_spare_vault_opens(setup: &Setup, steps: &Steps) -> Result<(), CommandError> {
    if steps.slot == SlotStep::None || terminal::is_interactive() {
        return Ok(());
    }

    let vault = &setup.spare.vault;
    let connected = session::connect(vault).await;
    match connected {
        Ok(_) => Ok(()),
        Err(error) if error.code == ErrorCode::VaultLocked => Err(CommandError::new(
            ErrorCode::VaultLocked,
            format!(
                "the vault {vault} of --identity seals the CI identity's slot, and it is locked; open it first with `xxx vault unlock {vault}`: the secret flags here open the CI vault"
            ),
        )),
        Err(error) => Err(error),
    }
}

/// The steps in their order (`ci_setup`): vault, recovery code, account, branch with slot and
/// workflow, vault secret, pull request.
async fn set_up(
    arguments: &CreateArguments,
    setup: &Setup,
    found: &Found,
    steps: &Steps,
) -> Result<CiCreated, CommandError> {
    let ci = &setup.ci;
    let password = CiPassword::read(&arguments.local_password)?;

    // The recovery code goes into its secret right after the vault is made: a later step that
    // fails leaves the vault usable, and the next run goes on from it.
    if steps.make_vault {
        let sync_file = arguments
            .sync_file
            .clone()
            .context("--sync-file is checked before")?;
        let recovery_code = create_ci_vault(ci, sync_file, &password).await?;
        ci_setup::set_recovery_code_secret(setup, &recovery_code)?;
        eprintln!(
            "{}: secret {} set",
            setup.repository,
            ci_setup::RECOVERY_CODE_SECRET
        );
    }

    let mut ci_session = None;
    if steps.needs_the_ci_vault() {
        let opened = command_session(&ci.vault, &password.secrets()).await?;
        ci_session = Some(opened);
    }

    let mut account = None;
    let mut written = Ok(());
    if steps.make_account {
        let made = create_ci_account(ci, &arguments.xsystem, &arguments.network);
        written = made.map(|answer| {
            account = Some(answer);
        });
    }
    if written.is_ok() && steps.writes_files() {
        let ci_client = ci_session.as_mut().map(|(client, _)| client);
        written = write_on_the_branch(setup, steps, ci_client).await;
    }

    // The CI vault locks whatever the steps above came to.
    if let Some((_, opened)) = ci_session {
        end_command_session(opened).await;
    }
    written?;

    if steps.set_vault_secret {
        ci_setup::set_vault_secret(setup)?;
        eprintln!(
            "{}: secret {} set",
            setup.repository,
            ci_setup::VAULT_SECRET
        );
    }

    let pull_request = match steps.writes_files() {
        true => ci_setup::open_pull_request(setup, &steps.paths(&setup.instance))?,
        false => None,
    };
    if found.ci_made_elsewhere() {
        eprintln!("{ci}: its vault is on another computer; only the workflow was written here");
    }

    Ok(CiCreated {
        repository: setup.repository.clone(),
        ci: ci.to_string(),
        plan: Vec::new(),
        account,
        pull_request,
        preview: false,
    })
}

/// The CI vault's local password: read once from its flag, and kept for the session that opens
/// the vault; without a flag, asked at the terminal each time.
struct CiPassword {
    password: Option<Zeroizing<String>>,
    /// The file the session reads it from: the one the flag named, or a private copy of what
    /// standard input gave.
    file: Option<PathBuf>,
    _kept: Option<tempfile::NamedTempFile>,
}

impl CiPassword {
    fn read(flags: &LocalPasswordArgs) -> Result<Self, CommandError> {
        let Some(source) = flags.source() else {
            return Ok(Self {
                password: None,
                file: None,
                _kept: None,
            });
        };

        let password = read_secret(&source, "the CI vault's local password")?;
        let (file, kept) = match source {
            SecretSource::File(file) => (file, None),
            SecretSource::Stdin => {
                let kept = keep_in_private_file(&password, "the CI vault's local password")?;
                (kept.path().to_path_buf(), Some(kept))
            }
        };

        Ok(Self {
            password: Some(password),
            file: Some(file),
            _kept: kept,
        })
    }

    /// The secret flags of the session that opens the CI vault for this command.
    fn secrets(&self) -> VaultSecretArgs {
        VaultSecretArgs {
            local_password: LocalPasswordArgs {
                local_password_stdin: false,
                local_password_file: self.file.clone(),
            },
            pin: PinArgs {
                pin_stdin: false,
                pin_file: None,
            },
            recovery_code: RecoveryCodeArgs {
                recovery_code_stdin: false,
                recovery_code_file: None,
            },
        }
    }
}

/// Makes the CI vault, synced into `sync_file`, guarded by its local password and a recovery code,
/// as `vault create` makes it; returns the recovery code, which only the secret keeps (MG-3).
async fn create_ci_vault(
    ci: &VaultIdentity,
    sync_file: PathBuf,
    password: &CiPassword,
) -> Result<Zeroizing<String>, CommandError> {
    let at_terminal = terminal::is_interactive();
    if password.password.is_none() && !at_terminal {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "nobody can type the CI vault's local password here: give it with --local-password-stdin or --local-password-file",
        ));
    }

    let choices = Choices {
        place: NewPlace::InFile(sync_file),
        yubikey: false,
        local_guard: NewLocalGuard::Password,
        recovery_code: true,
        backup: None,
        backup_recovery_code: false,
    };
    let request = CreateRequest {
        name: &ci.vault,
        choices: &choices,
        password: password.password.clone(),
        pin: None,
        at_terminal,
    };
    // The code is not shown: the secret keeps it.
    let keep_code = |_: &str| Ok(());

    let vaults = vaults()?;
    let created = create(&vaults, request, keep_code).await?;
    for warning in &created.warnings {
        eprintln!("warning: {warning}");
    }
    eprintln!("{}: created", ci.vault);

    let recovery_code = created
        .recovery_code
        .context("the new CI vault has no recovery code")?;

    Ok(Zeroizing::new(recovery_code))
}

/// The CI identity and its account, paid by the XSystem's registrar: `account create` of this
/// program, in the CI vault's running session; returns its answer.
fn create_ci_account(
    ci: &VaultIdentity,
    xsystem: &str,
    network: &NetworkArgs,
) -> Result<Value, CommandError> {
    let program = std::env::current_exe().context("cannot find this program")?;
    let output = std::process::Command::new(program)
        .args(["account", "create", &ci.identity, "--vault", &ci.vault])
        .args(["--xsystem", xsystem, "--network", &network.network])
        .args(["-o", "json"])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .context("cannot start xxx account create")?;

    if !output.status.success() {
        // It said why on standard error, or in its JSON on standard output.
        let said = String::from_utf8_lossy(&output.stdout);
        return Err(anyhow::anyhow!(
            "xxx account create {} --vault {} failed {}",
            ci.identity,
            ci.vault,
            said.trim()
        )
        .into());
    }

    let answer = serde_json::from_slice(&output.stdout)
        .context("xxx account create printed no JSON object")?;

    Ok(answer)
}

/// Writes the slot or the new stack, and the workflow, on the new branch of the pull request. A
/// failure goes back to the base branch and says so.
async fn write_on_the_branch(
    setup: &Setup,
    steps: &Steps,
    ci_session: Option<&mut Client>,
) -> Result<(), CommandError> {
    ci_setup::switch_to_the_branch(setup)?;

    let written = write_slot_and_workflow(setup, steps, ci_session).await;
    if let Err(error) = written {
        let left = ci_setup::leave_the_branch(setup);
        return Err(anyhow::anyhow!("{error:#}; {left}").into());
    }

    Ok(())
}

async fn write_slot_and_workflow(
    setup: &Setup,
    steps: &Steps,
    ci_session: Option<&mut Client>,
) -> anyhow::Result<()> {
    if steps.slot != SlotStep::None {
        let ci_session = ci_session.context("the CI vault is open for its slot")?;
        write_ci_slot(setup, steps.slot, ci_session).await?;
    }

    if steps.write_workflow {
        ci_setup::write_workflow(setup)?;
        eprintln!("{}: written", ci_setup::WORKFLOW_FILE);
    }

    Ok(())
}

/// The CI identity's slot: in a new stack beside a spare one of `--identity` (MG-6), else sealed
/// with a slot that opens here. The vault of `--identity` runs for it, and locks again when this
/// command opened it.
async fn write_ci_slot(
    setup: &Setup,
    slot: SlotStep,
    ci_session: &mut Client,
) -> anyhow::Result<()> {
    let instance = &setup.instance;
    let ci = &setup.ci;
    let spare = &setup.spare;

    let (mut spare_session, opened) = open_the_spare_vault(&spare.vault).await?;

    let written = match slot {
        SlotStep::NewStack => {
            create_stack_with_two_slots(setup, ci_session, &mut spare_session).await
        }
        SlotStep::AddSlot => instance::add_slot(&instance.program(), ci, ci_session)
            .await
            .map(|_| ()),
        SlotStep::None => Ok(()),
    };

    end_command_session(opened).await;
    written?;

    match slot {
        SlotStep::NewStack => eprintln!(
            "stack {}: made, with slots of {ci} and {spare}",
            instance.stack
        ),
        _ => eprintln!("stack {}: slot of {ci} added", instance.stack),
    }

    Ok(())
}

async fn create_stack_with_two_slots(
    setup: &Setup,
    ci_session: &mut Client,
    spare_session: &mut Client,
) -> anyhow::Result<()> {
    let pulumi = Pulumi::prepare().await?;
    let holders = vec![
        SlotHolder {
            identity: &setup.ci,
            session: ci_session,
        },
        SlotHolder {
            identity: &setup.spare,
            session: spare_session,
        },
    ];

    instance::create_stack_with_slots(&pulumi, &setup.instance, holders).await?;

    Ok(())
}

/// The session of `--identity`'s vault: the running one, or one opened at the terminal for this
/// command (checked before anything was made).
async fn open_the_spare_vault(vault: &str) -> anyhow::Result<(Client, OpenedForCommand)> {
    let no_secret = CiPassword {
        password: None,
        file: None,
        _kept: None,
    };
    let opened = command_session(vault, &no_secret.secrets()).await;

    opened.map_err(|error| anyhow::anyhow!(error.message))
}

fn show(created: &CiCreated, format: Format) -> CommandResult {
    if format == Format::Json {
        print_json(created)?;

        return Ok(Outcome::Done);
    }

    if created.preview {
        for line in &created.plan {
            println!("{line}");
        }
        println!("nothing made (--preview)");

        return Ok(Outcome::Done);
    }

    match &created.pull_request {
        Some(url) => {
            println!("Pull request: {url}");
            eprintln!("Its preview shows the signatures; merging it deploys from GitHub Actions.");
        }
        None => println!("Nothing to commit: no pull request."),
    }

    Ok(Outcome::Done)
}
