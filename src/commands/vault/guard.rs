//! `xxx vault guard …`: what opens a vault. Portable guards (`yubikey`, `recovery-code`) travel
//! with the vault and open it on any computer; local guards (`local-password`, `local-yubikey`)
//! open it on this computer only. Every change is proven by a YubiKey of the vault or its
//! recovery code, never by the local password; the flows are `xkeys_xxx_cli::guard_change`.

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use xkeys_xxx_cli::guard_change::{
    GuardChanged, GuardKind, ListedGuard, NewGuard, Proof, UnlinkQuestion, add_guard, list_guards,
    remove_guard,
};

use super::{chosen_vaults, opening_error, vaults};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_columns, print_json};
use crate::secrets::{LocalPasswordArgs, PinArgs, RecoveryCodeArgs, SecretSource, read_secret};
use crate::terminal::{self, YesArgs};

pub const LIST_EXAMPLES: &str = "Examples:
  xxx vault guard list work
  xxx vault guard list work -o json";

pub const ADD_EXAMPLES: &str = "Examples:
  xxx vault guard add work yubikey
  xxx vault guard add work recovery-code
  xxx vault guard add work local-password --recovery-code-file ~/work.code";

pub const REMOVE_EXAMPLES: &str = "Examples:
  xxx vault guard remove work local-password
  xxx vault guard remove work yubikey --key key-1a2b3c4d5e6f7a8b";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The guards of a vault: portable ones open it anywhere, local ones on this computer only
    #[command(after_long_help = LIST_EXAMPLES)]
    List(ListArguments),

    /// Add a guard, proven by a YubiKey of the vault or its recovery code
    #[command(after_long_help = ADD_EXAMPLES)]
    Add(AddArguments),

    /// Remove a guard, proven by a YubiKey of the vault or its recovery code
    #[command(after_long_help = REMOVE_EXAMPLES)]
    Remove(RemoveArguments),
}

impl Command {
    pub(super) fn output_format(&self) -> Format {
        match self {
            Self::List(arguments) => arguments.output.format,
            Self::Add(arguments) => arguments.output.format,
            Self::Remove(arguments) => arguments.output.format,
        }
    }
}

pub(super) async fn run(command: &Command) -> CommandResult {
    match command {
        Command::List(arguments) => list(arguments),
        Command::Add(arguments) => add(arguments).await,
        Command::Remove(arguments) => remove(arguments).await,
    }
}

/// The kinds of guard, as `add` and `remove` name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Kind {
    /// A code shown once; it opens the vault on any computer
    RecoveryCode,
    /// The plugged-in YubiKey; it opens the vault on any computer
    Yubikey,
    /// A password of this computer, which never leaves it
    LocalPassword,
    /// The plugged-in YubiKey; it opens the vault on this computer only
    LocalYubikey,
}

impl Kind {
    fn guard_kind(self) -> GuardKind {
        match self {
            Self::RecoveryCode => GuardKind::RecoveryCode,
            Self::Yubikey => GuardKind::Yubikey,
            Self::LocalPassword => GuardKind::LocalPassword,
            Self::LocalYubikey => GuardKind::LocalYubikey,
        }
    }
}

/// The secrets that prove a change: a YubiKey's PIN or the recovery code.
#[derive(Debug, Args)]
struct ProofArgs {
    #[command(flatten)]
    pin: PinArgs,

    #[command(flatten)]
    recovery_code: RecoveryCodeArgs,
}

impl ProofArgs {
    fn read(&self) -> Result<Proof, CommandError> {
        let pin = match self.pin.source() {
            Some(source) => Some(read_secret(&source, "the PIN")?),
            None => None,
        };
        let recovery_code = match self.recovery_code.source() {
            Some(source) => Some(read_secret(&source, "the recovery code")?),
            None => None,
        };

        Ok(Proof {
            pin,
            recovery_code,
            at_terminal: terminal::is_interactive(),
        })
    }

    fn sources(&self) -> Vec<SecretSource> {
        [self.pin.source(), self.recovery_code.source()]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// Refuses two secrets from standard input: it gives one line.
fn check_one_from_stdin(sources: &[SecretSource]) -> Result<(), CommandError> {
    let from_stdin = sources
        .iter()
        .filter(|source| **source == SecretSource::Stdin)
        .count();

    if from_stdin > 1 {
        let refusal = anyhow::anyhow!(
            "standard input gives one secret at most; give the other with its --…-file"
        );
        return Err(refusal.into());
    }

    Ok(())
}

fn one_vault(vault: &str) -> Result<xkeys_xxx_cli::VaultHome, CommandError> {
    let vaults = vaults()?;
    chosen_vaults(&vaults, &[vault.to_owned()], false)?;

    let home = vaults.named(vault)?;

    Ok(home)
}

// xxx vault guard list

#[derive(Debug, Args)]
pub struct ListArguments {
    /// The vault
    #[arg(value_name = "VAULT")]
    vault: String,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct GuardList {
    vault: String,
    guards: Vec<ListedGuard>,
}

fn list(arguments: &ListArguments) -> CommandResult {
    let home = one_vault(&arguments.vault)?;
    let guards = list_guards(&home)?;

    match arguments.output.format {
        Format::Json => {
            let listed = GuardList {
                vault: home.name.clone(),
                guards,
            };
            print_json(&listed)?;
        }
        Format::Text => {
            let header = vec!["SCOPE".to_owned(), "KIND".to_owned(), "ID".to_owned()];
            let mut rows = vec![header];
            for guard in &guards {
                rows.push(vec![
                    guard.scope.to_string(),
                    guard.kind.to_string(),
                    guard.id.to_string(),
                ]);
            }

            print_columns(&rows);
        }
    }

    Ok(Outcome::Done)
}

// xxx vault guard add

#[derive(Debug, Args)]
pub struct AddArguments {
    /// The vault
    #[arg(value_name = "VAULT")]
    vault: String,

    /// What to add: recovery-code, yubikey, local-password or local-yubikey
    #[arg(value_name = "KIND", value_enum)]
    kind: Kind,

    #[command(flatten)]
    proof: ProofArgs,

    /// The new local password, for local-password
    #[command(flatten)]
    local_password: LocalPasswordArgs,

    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn add(arguments: &AddArguments) -> CommandResult {
    let mut sources = arguments.proof.sources();
    sources.extend(arguments.local_password.source());
    check_one_from_stdin(&sources)?;

    let shows_a_code = arguments.kind == Kind::RecoveryCode;
    let json = arguments.output.format == Format::Json;
    if shows_a_code && !arguments.yes.yes && (json || !terminal::is_interactive()) {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "the new recovery code is shown once, and someone must keep it: --yes says it is kept",
        ));
    }

    let gives_a_password = arguments.local_password.source().is_some();
    if gives_a_password && arguments.kind != Kind::LocalPassword {
        return Err(anyhow::anyhow!(
            "--local-password-stdin and --local-password-file give the password of local-password"
        )
        .into());
    }

    let home = one_vault(&arguments.vault)?;
    let proof = arguments.proof.read()?;
    let guard = match arguments.kind {
        Kind::RecoveryCode => NewGuard::RecoveryCode,
        Kind::Yubikey => NewGuard::Yubikey,
        Kind::LocalYubikey => NewGuard::LocalYubikey,
        Kind::LocalPassword => NewGuard::LocalPassword(new_local_password(arguments)?),
    };

    let yes = arguments.yes.yes;
    let keep_code = |code: &str| {
        if json {
            // The script keeps it from the output; --yes said so.
            return Ok(());
        }

        println!();
        println!("Recovery code, shown this once. Write it down and keep it off this computer:");
        println!();
        println!("    {code}");
        println!();

        let kept = terminal::confirm(
            "Is the code written down? It is not shown again.",
            &YesArgs { yes },
        )
        .map_err(|error| anyhow::anyhow!(error.message))?;
        if !kept {
            anyhow::bail!("nothing was saved; the command run again shows a new code");
        }

        Ok(())
    };

    let changed = add_guard(&home, guard, proof, keep_code)
        .await
        .map_err(opening_error)?;
    show_change(&changed, "added", arguments.output.format)?;

    Ok(Outcome::Done)
}

/// The password of `local-password`: from its flag, else typed twice at the terminal.
fn new_local_password(
    arguments: &AddArguments,
) -> Result<zeroize::Zeroizing<String>, CommandError> {
    if let Some(source) = arguments.local_password.source() {
        return read_secret(&source, "the new local password");
    }

    if !terminal::is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "nobody can type the new local password here: give it with --local-password-stdin or --local-password-file",
        ));
    }

    eprintln!("The local guard is a password of this computer, which never leaves it.");
    let password = xkeys_xxx_cli::ask_new_password()?;

    Ok(password)
}

// xxx vault guard remove

#[derive(Debug, Args)]
pub struct RemoveArguments {
    /// The vault
    #[arg(value_name = "VAULT")]
    vault: String,

    /// What to remove: recovery-code, yubikey, local-password or local-yubikey
    #[arg(value_name = "KIND", value_enum)]
    kind: Kind,

    /// The YubiKey to remove, by its id in `vault guard list`, when several guard the vault
    #[arg(long, value_name = "ID")]
    key: Option<String>,

    #[command(flatten)]
    proof: ProofArgs,

    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn remove(arguments: &RemoveArguments) -> CommandResult {
    check_one_from_stdin(&arguments.proof.sources())?;

    let home = one_vault(&arguments.vault)?;
    let proof = arguments.proof.read()?;

    let yes = arguments.yes.yes;
    let confirm_unlink = |question: &UnlinkQuestion| {
        let asked = format!(
            "Unlink these {} link(s) of {} on the server?",
            question.links, question.vault
        );

        terminal::confirm(&asked, &YesArgs { yes }).map_err(|error| anyhow::anyhow!(error.message))
    };

    let changed = remove_guard(
        &home,
        arguments.kind.guard_kind(),
        arguments.key.as_deref(),
        proof,
        confirm_unlink,
    )
    .await
    .map_err(opening_error)?;
    show_change(&changed, "removed", arguments.output.format)?;

    Ok(Outcome::Done)
}

fn show_change(changed: &GuardChanged, done: &str, format: Format) -> Result<(), CommandError> {
    if format == Format::Json {
        return print_json(changed);
    }

    let vault = &changed.vault;
    println!("{vault}: guard {} {done}", changed.guard.name());

    if changed.unlinked > 0 {
        eprintln!(
            "{vault}: {} link(s) on the server no longer find it",
            changed.unlinked
        );
    }
    if let Some(place) = &changed.place {
        match changed.waiting {
            true => eprintln!("{vault}: the change waits for {place}"),
            false => eprintln!("{vault}: {place} has the change"),
        }
    }
    if changed.locked_for_the_change {
        eprintln!("{vault}: it stays locked; xxx vault unlock {vault} opens it again");
    }

    Ok(())
}
