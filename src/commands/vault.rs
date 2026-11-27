//! `xxx vault …`: the vaults of this computer, where identities' keys are kept. The flows are
//! those of xkeys (`xkeys_xxx_cli`); this module reads the flags, asks only through the shared
//! layer and shows the results.

use std::ffi::OsString;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use xkeys_xxx_cli::Vaults;
use xkeys_xxx_cli::guards::Guard;
use xkeys_xxx_cli::lifetime::Lifetime;
use xkeys_xxx_cli::listing::{VaultSummary, summaries};
use xkeys_xxx_cli::lock::{Locked, lock};
use xkeys_xxx_cli::opening::{AnswerNeeded, GivenSecret, OpenRequest, Way, open};
use xkeys_xxx_cli::session::{Serving, SessionEnded, locked_because, serve, start_in_background};

use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::{LocalPasswordArgs, PinArgs, RecoveryCodeArgs, SecretSource, read_secret};
use crate::terminal;

pub const LIST_EXAMPLES: &str = "Examples:
  xxx vault list
  xxx vault list -o table
  xxx vault list -o json";

pub const UNLOCK_EXAMPLES: &str = "Examples:
  xxx vault unlock work
  xxx vault unlock work --for 2h --with recovery-code
  xxx vault unlock ci --local-password-file ~/.ci-password";

pub const LOCK_EXAMPLES: &str = "Examples:
  xxx vault lock work
  xxx vault lock --all";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// The vaults on this computer: their guards, where they sync, their identities
    #[command(after_long_help = LIST_EXAMPLES)]
    List(ListArguments),

    /// Open vaults and keep them open for this user's programs until they lock
    #[command(after_long_help = UNLOCK_EXAMPLES)]
    Unlock(UnlockArguments),

    /// Lock vaults now, whichever program opened them
    #[command(after_long_help = LOCK_EXAMPLES)]
    Lock(LockArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::List(arguments) => match arguments.format {
                ListFormat::Json => Format::Json,
                ListFormat::Text | ListFormat::Name | ListFormat::Table => Format::Text,
            },
            Self::Unlock(arguments) => arguments.output.format,
            Self::Lock(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::List(arguments) => runtime.block_on(list(arguments)),
        Command::Unlock(arguments) => runtime.block_on(unlock(arguments)),
        Command::Lock(arguments) => runtime.block_on(lock_vaults(arguments)),
    }
}

fn vaults() -> Result<Vaults, CommandError> {
    let vaults = Vaults::default_location()?;

    Ok(vaults)
}

/// The vaults named, each of which must be on this computer, or with `--all` every vault here.
fn chosen_vaults(
    vaults: &Vaults,
    names: &[String],
    all: bool,
) -> Result<Vec<String>, CommandError> {
    let mut here = vaults.names()?;
    here.sort();

    if all {
        return Ok(here);
    }

    for name in names {
        if !here.contains(name) {
            return Err(CommandError::new(
                ErrorCode::VaultNotFound,
                format!("there is no vault {name} on this computer"),
            ));
        }
    }

    Ok(names.to_vec())
}

fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

/// `3h12m`, `40m`, or `now` for a moment that has passed.
fn time_until(moment: u64, now: u64) -> String {
    let minutes = moment.saturating_sub(now).div_ceil(60);

    match (minutes / 60, minutes % 60) {
        (0, 0) => "now".to_owned(),
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes}m"),
    }
}

// xxx vault list

/// The formats of `vault list`: those of every list, and `table`, framed with every identity on
/// a line of its own (a named exception the owner chose).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum ListFormat {
    /// One line per vault
    #[default]
    Text,
    /// One JSON object on standard output
    Json,
    /// The vaults' names, one per line
    Name,
    /// Framed, every identity on its own line with its accounts
    Table,
}

#[derive(Debug, Args)]
pub struct ListArguments {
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
struct VaultList {
    vaults: Vec<VaultSummary>,
}

async fn list(arguments: &ListArguments) -> CommandResult {
    let vaults = vaults()?;
    let listed = summaries(&vaults).await?;
    let now = seconds_now();

    match arguments.format {
        ListFormat::Json => print_json(&VaultList { vaults: listed })?,
        ListFormat::Name => {
            for vault in &listed {
                println!("{}", vault.name);
            }
        }
        ListFormat::Text => print_lines(&listed, now),
        ListFormat::Table => print_framed(&listed, now),
    }

    Ok(Outcome::Done)
}

fn status_text(vault: &VaultSummary, now: u64) -> String {
    match &vault.session {
        Some(session) => format!("unlocked, locks in {}", time_until(session.locks_at, now)),
        None => "locked".to_owned(),
    }
}

fn guards_text(guards: &[Guard]) -> String {
    let names: Vec<&str> = guards.iter().map(|guard| guard.name()).collect();

    match names.is_empty() {
        true => "-".to_owned(),
        false => names.join(", "),
    }
}

fn sync_text(vault: &VaultSummary) -> String {
    let Some(sync) = &vault.sync else {
        return "this computer only".to_owned();
    };

    match sync.changes_waiting {
        true => format!("{} (changes waiting)", sync.place),
        false => sync.place.clone(),
    }
}

fn identities_text(vault: &VaultSummary) -> String {
    let Some(identities) = &vault.identities else {
        return "unknown until opened".to_owned();
    };

    let names: Vec<&str> = identities
        .iter()
        .map(|identity| identity.name.as_str())
        .collect();

    match names.is_empty() {
        true => "-".to_owned(),
        false => names.join(", "),
    }
}

fn print_lines(listed: &[VaultSummary], now: u64) {
    if listed.is_empty() {
        eprintln!("there are no vaults on this computer");

        return;
    }

    let header = [
        "VAULT".to_owned(),
        "STATUS".to_owned(),
        "PORTABLE".to_owned(),
        "LOCAL".to_owned(),
        "SYNC".to_owned(),
        "IDENTITIES".to_owned(),
    ];
    let mut rows = vec![header];
    for vault in listed {
        let row = [
            vault.name.clone(),
            status_text(vault, now),
            guards_text(&vault.portable_guards),
            guards_text(&vault.local_guards),
            sync_text(vault),
            identities_text(vault),
        ];
        rows.push(row);
    }

    let columns = rows[0].len();
    let widths: Vec<usize> = (0..columns)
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
}

fn print_framed(listed: &[VaultSummary], now: u64) {
    let mut table = comfy_table::Table::new();
    table.load_preset(comfy_table::presets::UTF8_FULL);
    table.set_header(["Vault", "Status", "Guards", "Sync", "Identities"]);

    for vault in listed {
        let guards = format!(
            "portable: {}\nlocal: {}",
            guards_text(&vault.portable_guards),
            guards_text(&vault.local_guards)
        );

        let identities = match &vault.identities {
            None => "unknown until opened".to_owned(),
            Some(identities) => identities
                .iter()
                .map(|identity| {
                    let accounts: Vec<String> = identity
                        .accounts
                        .iter()
                        .map(|account| format!("{} {}", account.account_id, account.name))
                        .collect();
                    let default = match identity.default {
                        true => " (default)",
                        false => "",
                    };

                    match accounts.is_empty() {
                        true => format!("{}{default}", identity.name),
                        false => format!("{}{default}: {}", identity.name, accounts.join(", ")),
                    }
                })
                .collect::<Vec<String>>()
                .join("\n"),
        };

        table.add_row([
            vault.name.clone(),
            status_text(vault, now),
            guards,
            sync_text(vault),
            identities,
        ]);
    }

    println!("{table}");
}

// xxx vault unlock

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
    #[arg(long = "for", value_name = "DURATION", default_value = "12h", value_parser = Lifetime::parse)]
    lifetime: Lifetime,

    /// What opens it: yubikey, local or recovery-code [default: a plugged-in YubiKey of the
    /// vault, else its local password, else its recovery code]
    #[arg(long, value_name = "WAY", value_enum, hide_possible_values = true)]
    with: Option<WithWay>,

    /// Keep the session in this terminal; Ctrl-C or closing the terminal locks it
    #[arg(long, conflicts_with = "all")]
    foreground: bool,

    #[command(flatten)]
    local_password: LocalPasswordArgs,

    #[command(flatten)]
    pin: PinArgs,

    #[command(flatten)]
    recovery_code: RecoveryCodeArgs,

    #[command(flatten)]
    output: OutputArgs,

    /// Run as the session a background unlock starts: open the vault, say so, leave the terminal
    #[arg(long, hide = true)]
    serve_in_background: bool,
}

impl UnlockArguments {
    /// The secret flags given, each with the name it reads by.
    fn given_sources(&self) -> Vec<(SecretKind, SecretSource)> {
        let sources = [
            (SecretKind::LocalPassword, self.local_password.source()),
            (SecretKind::Pin, self.pin.source()),
            (SecretKind::RecoveryCode, self.recovery_code.source()),
        ];

        sources
            .into_iter()
            .filter_map(|(kind, source)| source.map(|source| (kind, source)))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SecretKind {
    LocalPassword,
    Pin,
    RecoveryCode,
}

impl SecretKind {
    fn what(self) -> &'static str {
        match self {
            Self::LocalPassword => "the local password",
            Self::Pin => "the PIN",
            Self::RecoveryCode => "the recovery code",
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Self::LocalPassword => "--local-password",
            Self::Pin => "--pin",
            Self::RecoveryCode => "--recovery-code",
        }
    }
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

async fn unlock(arguments: &UnlockArguments) -> CommandResult {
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
    let given = arguments.given_sources();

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

    if given.len() > 1 {
        return Err(anyhow::anyhow!(
            "a vault opens one way: give the local password, the YubiKey's PIN or the recovery code"
        )
        .into());
    }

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

    for (kind, source) in arguments.given_sources() {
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
async fn session_locks_at(vault: &str) -> Result<Option<u64>, CommandError> {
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

    let given = read_given_secret(arguments)?;
    let lifetime = arguments.lifetime;

    let opened_line = match arguments.serve_in_background {
        // The process that started the session tells the person.
        true => None,
        false => Some(format!(
            "{name}: unlocked in this terminal for {lifetime}; Ctrl-C or closing the terminal locks it"
        )),
    };
    let serving = Serving {
        lifetime,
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

fn read_given_secret(arguments: &UnlockArguments) -> Result<Option<GivenSecret>, CommandError> {
    let Some((kind, source)) = arguments.given_sources().into_iter().next() else {
        return Ok(None);
    };

    let secret = read_secret(&source, kind.what())?;
    let given = match kind {
        SecretKind::LocalPassword => GivenSecret::LocalPassword(secret),
        SecretKind::Pin => GivenSecret::Pin(secret),
        SecretKind::RecoveryCode => GivenSecret::RecoveryCode(secret),
    };

    Ok(Some(given))
}

/// A secret no flag gave and no terminal can ask is `answer_needed`.
fn opening_error(error: anyhow::Error) -> CommandError {
    if let Some(needed) = error.downcast_ref::<AnswerNeeded>() {
        return CommandError::new(ErrorCode::AnswerNeeded, needed.message.clone());
    }

    CommandError::from(error)
}

// xxx vault lock

#[derive(Debug, Args)]
pub struct LockArguments {
    /// The vaults to lock
    #[arg(value_name = "VAULT", required_unless_present = "all")]
    vaults: Vec<String>,

    /// Every vault on this computer
    #[arg(long, conflicts_with = "vaults")]
    all: bool,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct LockedVaults {
    vaults: Vec<Locked>,
}

async fn lock_vaults(arguments: &LockArguments) -> CommandResult {
    let vaults = vaults()?;
    let names = chosen_vaults(&vaults, &arguments.vaults, arguments.all)?;

    let mut locked = Vec::new();
    for name in names {
        let one = lock(&name).await?;
        locked.push(one);
    }

    match arguments.output.format {
        Format::Json => print_json(&LockedVaults { vaults: locked })?,
        Format::Text => {
            for vault in &locked {
                let line = match vault.was_unlocked {
                    true => format!("{}: locked", vault.vault),
                    false => format!("{}: locked already", vault.vault),
                };
                println!("{line}");
            }
        }
    }

    Ok(Outcome::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_until_a_moment_is_rounded_up_to_a_minute() {
        assert_eq!(time_until(1_000, 1_000), "now");
        assert_eq!(time_until(1_001, 1_000), "1m");
        assert_eq!(time_until(1_000 + 3 * 3600 + 12 * 60, 1_000), "3h12m");
        assert_eq!(time_until(1_000 + 2 * 3600, 1_000), "2h");
    }
}
