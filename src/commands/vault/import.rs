//! `xxx vault import`: a vault brought onto this computer from its `.xkeys` file, a backup or
//! the file it syncs in; with `--unlock-for` its session starts at once, as CI needs it.

use std::ffi::OsString;

use anyhow::Context;
use clap::{Args, ValueEnum};
use xkeys_xxx_cli::import::{ImportRequest, Imported, NewLocalGuard, import, name_of_file};
use xkeys_xxx_cli::lifetime::Lifetime;
use xkeys_xxx_cli::opening::{GivenSecret, OpenRequest, Way};
use xkeys_xxx_cli::session::start_in_background;

use super::{guards_text, opening_error, vaults};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::{LocalPasswordArgs, PinArgs, RecoveryCodeArgs, SecretSource, read_secret};
use crate::terminal;

pub const IMPORT_EXAMPLES: &str = "Examples:
  xxx vault import ~/backups/work.xkeys
  xxx vault import ./vaults/ci.xkeys ci --sync --recovery-code-stdin --unlock-for 30m";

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
    pub(super) output: OutputArgs,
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

pub(super) async fn import_vault(arguments: &ImportArguments) -> CommandResult {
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
