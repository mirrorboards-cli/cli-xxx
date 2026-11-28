//! `xxx vault unlock`: a vault opened once and kept open by its session for this user's
//! programs until it locks. By default the session is xxx run again in the background with the
//! hidden `--serve-in-background`; with `--foreground` it stays in this terminal.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::Context;
use clap::{Args, ValueEnum};
use serde::Serialize;
use xkeys_xxx_cli::Vaults;
use xkeys_xxx_cli::lifetime::Lifetime;
use xkeys_xxx_cli::opening::{OpenRequest, Way, open};
use xkeys_xxx_cli::session::{
    Serving, SessionEnded, SessionPlace, locked_because, serve, start_in_background,
};

use super::{chosen_vaults, opening_error, seconds_now, time_until, vaults};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::{SecretSource, VaultSecretArgs};
use crate::terminal;

pub const UNLOCK_EXAMPLES: &str = "Examples:
  xxx vault unlock work
  xxx vault unlock work --for 2h --with recovery-code
  xxx vault unlock ci --local-password-file ~/.ci-password";

/// What opens the vault, as `--with` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum WithWay {
    Yubikey,
    /// The local guard: a password of this computer
    Local,
    RecoveryCode,
}

impl WithWay {
    fn way(self) -> Way {
        match self {
            Self::Yubikey => Way::Yubikey,
            Self::Local => Way::Local,
            Self::RecoveryCode => Way::RecoveryCode,
        }
    }
}

#[derive(Debug, Args)]
pub struct UnlockArguments {
    /// The vaults to unlock
    #[arg(value_name = "VAULT", required_unless_present = "all")]
    vaults: Vec<String>,

    /// Every vault on this computer, one after another
    #[arg(long, conflicts_with = "vaults")]
    all: bool,

    /// Until it locks again: 30m, 2h, 12h; at most 24h
    #[arg(
        long = "for",
        value_name = "DURATION",
        default_value = "12h",
        value_parser = Lifetime::parse
    )]
    lifetime: Lifetime,

    /// What opens it: yubikey, local or recovery-code [default: a plugged-in YubiKey of the
    /// vault, else its local password, else its recovery code]
    #[arg(long, value_name = "WAY", value_enum, hide_possible_values = true)]
    with: Option<WithWay>,

    /// Keep the session in this terminal; Ctrl-C or closing the terminal locks it
    #[arg(long, conflicts_with = "all")]
    foreground: bool,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,

    /// Run as the session a background unlock starts: open the vault, say so, leave the terminal
    #[arg(long, hide = true)]
    serve_in_background: bool,

    /// With --serve-in-background: listen in this directory, for the one command that opened the
    /// vault for itself, and not where every program finds the session
    #[arg(
        long,
        hide = true,
        value_name = "DIR",
        requires = "serve_in_background"
    )]
    serve_for_command: Option<PathBuf>,
}

/// One vault the command unlocked, or found unlocked.
#[derive(Debug, Serialize)]
struct Unlocked {
    vault: String,
    unlocked_already: bool,
    /// When it locks, Unix seconds.
    locks_at: Option<u64>,
}

#[derive(Debug, Serialize)]
struct UnlockedVaults {
    vaults: Vec<Unlocked>,
}

pub(super) async fn unlock(arguments: &UnlockArguments) -> CommandResult {
    check_unlock_flags(arguments)?;
    let vaults = vaults()?;

    let serves_here = arguments.serve_in_background || arguments.foreground;
    if serves_here {
        return serve_here(&vaults, arguments).await;
    }

    let names = chosen_vaults(&vaults, &arguments.vaults, arguments.all)?;
    let program =
        std::env::current_exe().context("cannot find this program to start the session")?;

    let mut unlocked = Vec::new();
    let mut stayed_locked = Vec::new();
    for name in names {
        if let Some(locks_at) = session_locks_at(&name).await? {
            unlocked.push(Unlocked {
                vault: name,
                unlocked_already: true,
                locks_at: Some(locks_at),
            });
            continue;
        }

        let session_arguments = session_arguments(&name, arguments);
        let started = start_in_background(&name, &program, &session_arguments);
        match started {
            Ok(()) => {}
            Err(error) if error.is::<SessionEnded>() => {
                // The session wrote at this terminal why the vault did not open.
                stayed_locked.push(name);
                continue;
            }
            Err(error) => {
                return Err(error.into());
            }
        }

        let locks_at = session_locks_at(&name).await?;
        unlocked.push(Unlocked {
            vault: name,
            unlocked_already: false,
            locks_at,
        });
    }

    let now = seconds_now();
    match arguments.output.format {
        Format::Json => print_json(&UnlockedVaults { vaults: unlocked })?,
        Format::Text => {
            for vault in &unlocked {
                println!("{}", unlocked_line(vault, arguments.lifetime, now));
            }
        }
    }

    if !stayed_locked.is_empty() {
        return Err(CommandError::new(
            ErrorCode::Failed,
            format!("{} stayed locked", stayed_locked.join(", ")),
        ));
    }

    Ok(Outcome::Done)
}

/// Refuses flags that do not go together, before anything is asked.
fn check_unlock_flags(arguments: &UnlockArguments) -> Result<(), CommandError> {
    let given = arguments.secrets.given_sources();

    let from_stdin = given
        .iter()
        .filter(|(_, source)| *source == SecretSource::Stdin)
        .count();
    if from_stdin > 1 {
        return Err(anyhow::anyhow!(
            "standard input gives one secret at most; give the other with its --…-file"
        )
        .into());
    }

    arguments.secrets.check_one_at_most()?;

    let several_vaults = arguments.all || arguments.vaults.len() > 1;
    if !given.is_empty() && several_vaults {
        return Err(anyhow::anyhow!(
            "a secret given by a flag opens one vault; unlock the vaults one by one"
        )
        .into());
    }

    let serves_here = arguments.foreground || arguments.serve_in_background;
    if serves_here && arguments.vaults.len() != 1 {
        return Err(
            anyhow::anyhow!("the session in this process is of one vault; name one vault").into(),
        );
    }

    Ok(())
}

/// The command line of the session process: this command for one vault, its secrets still to be
/// read by the session (which shares this terminal and standard input), and the hidden flag.
fn session_arguments(vault: &str, arguments: &UnlockArguments) -> Vec<OsString> {
    let mut words: Vec<OsString> = vec![
        "vault".into(),
        "unlock".into(),
        vault.into(),
        "--for".into(),
        arguments.lifetime.to_string().into(),
    ];

    if let Some(with) = arguments.with {
        words.push("--with".into());
        words.push(with.way().flag_value().into());
    }

    for (kind, source) in arguments.secrets.given_sources() {
        match source {
            SecretSource::Stdin => {
                words.push(format!("{}-stdin", kind.flag()).into());
            }
            SecretSource::File(file) => {
                words.push(format!("{}-file", kind.flag()).into());
                words.push(file.into_os_string());
            }
        }
    }

    words.push("--serve-in-background".into());

    words
}

/// When the session of `vault` locks; `None` while it is locked.
pub(super) async fn session_locks_at(vault: &str) -> Result<Option<u64>, CommandError> {
    let socket = xkeys_session::SessionSocket::of_vault(vault)?;

    let connected = xkeys_session::Client::connect_shared(&socket).await;
    let mut session = match connected {
        Ok(session) => session,
        Err(error) if error.is::<xkeys_session::SessionNotRunning>() => {
            return Ok(None);
        }
        Err(error) => {
            return Err(error.into());
        }
    };

    let status = session.status().await?;

    Ok(Some(status.locks_at))
}

fn unlocked_line(unlocked: &Unlocked, lifetime: Lifetime, now: u64) -> String {
    let vault = &unlocked.vault;

    match (unlocked.unlocked_already, unlocked.locks_at) {
        (true, Some(locks_at)) => {
            format!(
                "{vault}: unlocked already, locks in {}",
                time_until(locks_at, now)
            )
        }
        _ => format!("{vault}: unlocked for {lifetime}; xxx vault lock {vault} locks it now"),
    }
}

/// The session in this process: in this terminal with `--foreground`, or as the background
/// process that leaves it once the vault is open.
async fn serve_here(vaults: &Vaults, arguments: &UnlockArguments) -> CommandResult {
    let name = &arguments.vaults[0];
    chosen_vaults(vaults, &arguments.vaults, false)?;
    let home = vaults.named(name)?;

    let given = arguments.secrets.read_given()?;
    let lifetime = arguments.lifetime;

    let opened_line = match arguments.serve_in_background {
        // The process that started the session tells the person.
        true => None,
        false => Some(format!(
            "{name}: unlocked in this terminal for {lifetime}; Ctrl-C or closing the terminal locks it"
        )),
    };
    let place = match &arguments.serve_for_command {
        Some(directory) => SessionPlace::ForOneCommand(directory.clone()),
        None => SessionPlace::Shared,
    };
    let serving = Serving {
        lifetime,
        place,
        leave_terminal_when_open: arguments.serve_in_background,
        opened_line,
    };

    let request = OpenRequest {
        vault: name,
        with: arguments.with.map(WithWay::way),
        given,
        at_terminal: terminal::is_interactive(),
    };

    let ended = serve(&home, serving, |vault| open(vault, request).map(drop))
        .await
        .map_err(opening_error)?;
    eprintln!("{name}: locked ({})", locked_because(&ended));

    Ok(Outcome::Done)
}
