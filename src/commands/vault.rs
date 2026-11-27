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
use xkeys_xxx_cli::import::{ImportRequest, Imported, NewLocalGuard, import, name_of_file};
use xkeys_xxx_cli::lifetime::Lifetime;
use xkeys_xxx_cli::listing::{VaultSummary, summaries};
use xkeys_xxx_cli::lock::{Locked, lock};
use xkeys_xxx_cli::opening::{AnswerNeeded, GivenSecret, OpenRequest, Way, open};
use xkeys_xxx_cli::session::{Serving, SessionEnded, locked_because, serve, start_in_background};

use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::{
    LocalPasswordArgs, PinArgs, RecoveryCodeArgs, SecretSource, VaultSecretArgs, read_secret,
};
use crate::terminal;

pub const LIST_EXAMPLES: &str = "Examples:
  xxx vault list
  xxx vault list -o table
  xxx vault list -o json";

pub const UNLOCK_EXAMPLES: &str = "Examples:
  xxx vault unlock work
  xxx vault unlock work --for 2h --with recovery-code
  xxx vault unlock ci --local-password-file ~/.ci-password";

pub const IMPORT_EXAMPLES: &str = "Examples:
  xxx vault import ~/backups/work.xkeys
  xxx vault import ./vaults/ci.xkeys ci --sync --recovery-code-stdin --unlock-for 30m";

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

    /// Bring a vault onto this computer from its .xkeys file: a backup, or the file it syncs in
    #[command(after_long_help = IMPORT_EXAMPLES)]
    Import(ImportArguments),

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
            Self::Import(arguments) => arguments.output.format,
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
        Command::Import(arguments) => runtime.block_on(import_vault(arguments)),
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
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,

    /// Run as the session a background unlock starts: open the vault, say so, leave the terminal
    #[arg(long, hide = true)]
    serve_in_background: bool,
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

    let given = arguments.secrets.read_given()?;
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

/// A secret no flag gave and no terminal can ask is `answer_needed`.
pub fn opening_error(error: anyhow::Error) -> CommandError {
    if let Some(needed) = error.downcast_ref::<AnswerNeeded>() {
        return CommandError::new(ErrorCode::AnswerNeeded, needed.message.clone());
    }

    CommandError::from(error)
}

// xxx vault import

/// What opens the imported copy once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ImportWay {
    Yubikey,
    RecoveryCode,
}

impl ImportWay {
    fn way(self) -> Way {
        match self {
            Self::Yubikey => Way::Yubikey,
            Self::RecoveryCode => Way::RecoveryCode,
        }
    }
}

/// The local guard `--local-guard` adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum LocalGuardKind {
    /// A password of this computer, asked twice
    Password,
    /// The plugged-in YubiKey, for this computer only; the copy then opens with its recovery code
    Yubikey,
}

#[derive(Debug, Args)]
pub struct ImportArguments {
    /// A vault's .xkeys file: a backup, or the file it syncs in
    #[arg(value_name = "FILE")]
    file: std::path::PathBuf,

    /// The vault's name on this computer [default: the file's name without .xkeys]
    #[arg(value_name = "NAME")]
    name: Option<String>,

    /// Keep the vault in sync with FILE from now on: each change goes there, and changes another
    /// computer put there come here
    #[arg(long)]
    sync: bool,

    /// What opens the copy once: yubikey or recovery-code [default: a plugged-in YubiKey of the
    /// vault, else its recovery code]
    #[arg(long, value_name = "WAY", value_enum, hide_possible_values = true)]
    with: Option<ImportWay>,

    /// Also add a local guard: password (of this computer) or yubikey (the plugged-in key)
    #[arg(long, value_name = "KIND", value_enum)]
    local_guard: Option<LocalGuardKind>,

    /// Leave the vault unlocked this long after the import, as vault unlock --for does
    #[arg(long, value_name = "DURATION", value_parser = Lifetime::parse)]
    unlock_for: Option<Lifetime>,

    #[command(flatten)]
    pin: PinArgs,

    #[command(flatten)]
    recovery_code: RecoveryCodeArgs,

    /// The password of the new local guard (--local-guard password)
    #[command(flatten)]
    local_password: LocalPasswordArgs,

    #[command(flatten)]
    output: OutputArgs,
}

/// Refuses flags that do not go together, before anything is read or asked.
fn check_import_flags(arguments: &ImportArguments) -> Result<(), CommandError> {
    let pin = arguments.pin.source();
    let code = arguments.recovery_code.source();
    let password = arguments.local_password.source();

    let from_stdin = [&pin, &code, &password]
        .iter()
        .filter(|source| matches!(source, Some(SecretSource::Stdin)))
        .count();
    if from_stdin > 1 {
        return Err(anyhow::anyhow!(
            "standard input gives one secret at most; give the other with its --…-file"
        )
        .into());
    }

    if pin.is_some() && code.is_some() {
        return Err(anyhow::anyhow!(
            "the copy opens one way: give the YubiKey's PIN or the recovery code"
        )
        .into());
    }

    let refused_with = match arguments.with {
        Some(ImportWay::Yubikey) => code.is_some(),
        Some(ImportWay::RecoveryCode) => pin.is_some(),
        None => false,
    };
    if refused_with {
        return Err(anyhow::anyhow!("--with and the secret given do not go together").into());
    }

    let pin_from_stdin = matches!(pin, Some(SecretSource::Stdin));
    if arguments.unlock_for.is_some() && pin_from_stdin {
        return Err(anyhow::anyhow!(
            "standard input gives the PIN once, and --unlock-for needs it twice: give it with --pin-file"
        )
        .into());
    }

    let wants_a_password = arguments.local_guard == Some(LocalGuardKind::Password);
    if password.is_some() && !wants_a_password {
        return Err(anyhow::anyhow!(
            "--local-password-stdin and --local-password-file give the password of --local-guard password"
        )
        .into());
    }
    if wants_a_password && password.is_none() && !terminal::is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "nobody can type the password of the local guard here: give it with --local-password-stdin or --local-password-file",
        ));
    }

    let opened_by_the_code = arguments.with == Some(ImportWay::RecoveryCode) || code.is_some();
    if arguments.local_guard == Some(LocalGuardKind::Yubikey) && !opened_by_the_code {
        return Err(anyhow::anyhow!(
            "--local-guard yubikey makes the plugged-in key the local guard, so the copy opens with its recovery code: add --with recovery-code"
        )
        .into());
    }

    Ok(())
}

async fn import_vault(arguments: &ImportArguments) -> CommandResult {
    check_import_flags(arguments)?;

    let name = match &arguments.name {
        Some(name) => name.clone(),
        None => name_of_file(&arguments.file)?,
    };

    // Standard input gives the recovery code once; --unlock-for needs it for the session too, so
    // it is kept in a file only this user may read until the session has read it.
    let code_source = arguments.recovery_code.source();
    let code = match &code_source {
        Some(source) => Some(read_secret(source, "the recovery code")?),
        None => None,
    };
    let kept_code = match (arguments.unlock_for, &code_source, &code) {
        (Some(_), Some(SecretSource::Stdin), Some(code)) => Some(kept_secret(code)?),
        _ => None,
    };

    let pin = match arguments.pin.source() {
        Some(source) => Some(read_secret(&source, "the PIN")?),
        None => None,
    };
    let given = match (pin, code) {
        (Some(pin), _) => Some(GivenSecret::Pin(pin)),
        (None, Some(code)) => Some(GivenSecret::RecoveryCode(code)),
        (None, None) => None,
    };

    let local_guard = match arguments.local_guard {
        None => None,
        Some(LocalGuardKind::Yubikey) => Some(NewLocalGuard::Yubikey),
        Some(LocalGuardKind::Password) => {
            let password = match arguments.local_password.source() {
                Some(source) => Some(read_secret(&source, "the local password")?),
                None => None,
            };

            Some(NewLocalGuard::Password(password))
        }
    };

    let request = ImportRequest {
        file: &arguments.file,
        name: &name,
        sync: arguments.sync,
        local_guard,
        opening: OpenRequest {
            vault: &name,
            with: arguments.with.map(ImportWay::way),
            given,
            at_terminal: terminal::is_interactive(),
        },
    };
    let vaults = vaults()?;
    let imported = import(&vaults, request).map_err(opening_error)?;

    match arguments.output.format {
        Format::Json => print_json(&imported)?,
        Format::Text => println!("{}", imported_line(&imported)),
    }

    let Some(lifetime) = arguments.unlock_for else {
        return Ok(Outcome::Done);
    };

    let code_file = match (&kept_code, &code_source) {
        (Some(kept), _) => Some(kept.path().to_path_buf()),
        (None, Some(SecretSource::File(file))) => Some(file.clone()),
        _ => None,
    };
    let session_arguments = import_session_arguments(&name, lifetime, arguments, code_file);
    let program =
        std::env::current_exe().context("cannot find this program to start the session")?;
    start_in_background(&name, &program, &session_arguments)
        .with_context(|| format!("{name} was imported, but its session did not start"))?;
    eprintln!("{name}: unlocked for {lifetime}; xxx vault lock {name} locks it now");

    Ok(Outcome::Done)
}

/// `work: imported from ~/work.xkeys; portable guards: recovery-code; no local guard; only on
/// this computer`
fn imported_line(imported: &Imported) -> String {
    let local = match imported.local_guards.is_empty() {
        true => "no local guard".to_owned(),
        false => format!("local guards: {}", guards_text(&imported.local_guards)),
    };
    let lives = match imported.synced {
        true => "syncs in that file from now on",
        false => "only on this computer",
    };

    format!(
        "{}: imported from {}; portable guards: {}; {local}; {lives}",
        imported.vault,
        imported.file,
        guards_text(&imported.portable_guards)
    )
}

/// A secret kept in a new file only this user may read; the file goes when the value is dropped.
fn kept_secret(secret: &str) -> Result<tempfile::NamedTempFile, CommandError> {
    use std::io::Write;

    let mut file = tempfile::Builder::new()
        .prefix("xxx-vault-import-")
        .tempfile()
        .context("cannot keep the recovery code for the session")?;
    writeln!(file, "{secret}").context("cannot keep the recovery code for the session")?;

    Ok(file)
}

/// The command line of the session `--unlock-for` starts, as `vault unlock` starts it.
fn import_session_arguments(
    vault: &str,
    lifetime: Lifetime,
    arguments: &ImportArguments,
    code_file: Option<std::path::PathBuf>,
) -> Vec<OsString> {
    let mut words: Vec<OsString> = vec![
        "vault".into(),
        "unlock".into(),
        vault.into(),
        "--for".into(),
        lifetime.to_string().into(),
    ];

    if let Some(with) = arguments.with {
        words.push("--with".into());
        words.push(with.way().flag_value().into());
    }
    if let Some(file) = code_file {
        words.push("--recovery-code-file".into());
        words.push(file.into_os_string());
    }
    if let Some(SecretSource::File(file)) = arguments.pin.source() {
        words.push("--pin-file".into());
        words.push(file.into_os_string());
    }
    words.push("--serve-in-background".into());

    words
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
