//! Secrets given without a terminal. Every secret has two flags, `--<secret>-stdin` and
//! `--<secret>-file`, and four fixed names: `local-password`, `pin`, `recovery-code` and
//! `slot-password`. Standard input gives its first line; a file gives its first line too, and
//! only its owner may read it (`chmod 600`). A secret is never an argument: the shell's history
//! would keep it.

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clap::Args;
use xkeys_xxx_cli::opening::GivenSecret;
use zeroize::Zeroizing;

use crate::outcome::CommandError;

/// Where a secret comes from when no terminal asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretSource {
    Stdin,
    File(PathBuf),
}

/// The password of the vault's local guard.
#[derive(Debug, Args)]
pub struct LocalPasswordArgs {
    /// Read the local password from the first line of standard input
    #[arg(long, conflicts_with = "local_password_file", help_heading = "Secrets")]
    pub local_password_stdin: bool,

    /// Read the local password from the first line of a file only you may read
    #[arg(long, value_name = "PATH", help_heading = "Secrets")]
    pub local_password_file: Option<PathBuf>,
}

impl LocalPasswordArgs {
    pub fn source(&self) -> Option<SecretSource> {
        source_of(self.local_password_stdin, &self.local_password_file)
    }
}

/// The PIN of a YubiKey.
#[derive(Debug, Args)]
pub struct PinArgs {
    /// Read the YubiKey's PIN from the first line of standard input
    #[arg(long, conflicts_with = "pin_file", help_heading = "Secrets")]
    pub pin_stdin: bool,

    /// Read the YubiKey's PIN from the first line of a file only you may read
    #[arg(long, value_name = "PATH", help_heading = "Secrets")]
    pub pin_file: Option<PathBuf>,
}

impl PinArgs {
    pub fn source(&self) -> Option<SecretSource> {
        source_of(self.pin_stdin, &self.pin_file)
    }
}

/// The recovery code of a vault.
#[derive(Debug, Args)]
pub struct RecoveryCodeArgs {
    /// Read the recovery code from the first line of standard input
    #[arg(long, conflicts_with = "recovery_code_file", help_heading = "Secrets")]
    pub recovery_code_stdin: bool,

    /// Read the recovery code from the first line of a file only you may read
    #[arg(long, value_name = "PATH", help_heading = "Secrets")]
    pub recovery_code_file: Option<PathBuf>,
}

impl RecoveryCodeArgs {
    pub fn source(&self) -> Option<SecretSource> {
        source_of(self.recovery_code_stdin, &self.recovery_code_file)
    }
}

/// The password of a stack's passphrase slot, not of a vault.
#[derive(Debug, Args)]
pub struct SlotPasswordArgs {
    /// Read the slot's password from the first line of standard input
    #[arg(long, conflicts_with = "slot_password_file", help_heading = "Secrets")]
    pub slot_password_stdin: bool,

    /// Read the slot's password from the first line of a file only you may read
    #[arg(long, value_name = "PATH", help_heading = "Secrets")]
    pub slot_password_file: Option<PathBuf>,
}

impl SlotPasswordArgs {
    pub fn source(&self) -> Option<SecretSource> {
        source_of(self.slot_password_stdin, &self.slot_password_file)
    }
}

/// The secrets that open a vault: the same flags on every command that opens a locked vault,
/// as `xxx vault unlock` takes them.
#[derive(Debug, Args)]
pub struct VaultSecretArgs {
    #[command(flatten)]
    pub local_password: LocalPasswordArgs,

    #[command(flatten)]
    pub pin: PinArgs,

    #[command(flatten)]
    pub recovery_code: RecoveryCodeArgs,
}

/// A secret that opens a vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultSecret {
    LocalPassword,
    Pin,
    RecoveryCode,
}

impl VaultSecret {
    pub fn what(self) -> &'static str {
        match self {
            Self::LocalPassword => "the local password",
            Self::Pin => "the PIN",
            Self::RecoveryCode => "the recovery code",
        }
    }

    /// The beginning of its two flags, e.g. `--pin` of `--pin-stdin` and `--pin-file`.
    pub fn flag(self) -> &'static str {
        match self {
            Self::LocalPassword => "--local-password",
            Self::Pin => "--pin",
            Self::RecoveryCode => "--recovery-code",
        }
    }
}

impl VaultSecretArgs {
    /// The secrets the flags give, with where each comes from.
    pub fn given_sources(&self) -> Vec<(VaultSecret, SecretSource)> {
        let sources = [
            (VaultSecret::LocalPassword, self.local_password.source()),
            (VaultSecret::Pin, self.pin.source()),
            (VaultSecret::RecoveryCode, self.recovery_code.source()),
        ];

        sources
            .into_iter()
            .filter_map(|(secret, source)| source.map(|source| (secret, source)))
            .collect()
    }

    /// Refuses more than one secret: a vault opens one way, and standard input gives one line.
    pub fn check_one_at_most(&self) -> Result<(), CommandError> {
        let given = self.given_sources();

        if given.len() > 1 {
            let refusal = anyhow::anyhow!(
                "a vault opens one way: give the local password, the YubiKey's PIN or the recovery code"
            );
            return Err(refusal.into());
        }

        Ok(())
    }

    /// The secret a flag gives, read now; `None` when no flag gives one.
    pub fn read_given(&self) -> Result<Option<GivenSecret>, CommandError> {
        self.check_one_at_most()?;

        let Some((secret, source)) = self.given_sources().into_iter().next() else {
            return Ok(None);
        };

        let text = read_secret(&source, secret.what())?;
        let given = match secret {
            VaultSecret::LocalPassword => GivenSecret::LocalPassword(text),
            VaultSecret::Pin => GivenSecret::Pin(text),
            VaultSecret::RecoveryCode => GivenSecret::RecoveryCode(text),
        };

        Ok(Some(given))
    }
}

fn source_of(from_stdin: bool, file: &Option<PathBuf>) -> Option<SecretSource> {
    if from_stdin {
        return Some(SecretSource::Stdin);
    }

    file.clone().map(SecretSource::File)
}

/// The secret `what` (e.g. "the local password") from `source`: its first line, without the
/// line end. An empty line, and a file others may read, are refused.
pub fn read_secret(source: &SecretSource, what: &str) -> Result<Zeroizing<String>, CommandError> {
    match source {
        SecretSource::Stdin => {
            let mut text = Zeroizing::new(String::new());
            std::io::stdin()
                .read_to_string(&mut text)
                .map_err(|error| {
                    anyhow::anyhow!("cannot read {what} from standard input: {error}")
                })?;

            first_line(&text, what, "standard input")
        }
        SecretSource::File(file) => read_private_file(file, what),
    }
}

fn read_private_file(file: &Path, what: &str) -> Result<Zeroizing<String>, CommandError> {
    let shown = file.display();

    let metadata = std::fs::metadata(file)
        .map_err(|error| anyhow::anyhow!("cannot read {what} from {shown}: {error}"))?;
    let others_may_read = metadata.permissions().mode() & 0o077 != 0;
    if others_may_read {
        let refusal = anyhow::anyhow!(
            "{shown} holds {what}, but others may read it; make it yours alone with `chmod 600 {shown}`"
        );
        return Err(refusal.into());
    }

    let text = std::fs::read_to_string(file)
        .map_err(|error| anyhow::anyhow!("cannot read {what} from {shown}: {error}"))?;
    let text = Zeroizing::new(text);

    first_line(&text, what, &shown.to_string())
}

fn first_line(text: &str, what: &str, source: &str) -> Result<Zeroizing<String>, CommandError> {
    let line = text.lines().next().unwrap_or_default();
    let line = line.trim_end_matches('\r');

    if line.is_empty() {
        return Err(anyhow::anyhow!("{source} gives no {what}").into());
    }

    Ok(Zeroizing::new(line.to_owned()))
}

/// A secret kept in a new file only this user may read, for a session that reads it after
/// standard input has given it once; the file goes when the value is dropped.
pub fn keep_in_private_file(
    secret: &str,
    what: &str,
) -> Result<tempfile::NamedTempFile, CommandError> {
    use std::io::Write;

    let cannot_keep =
        |error: std::io::Error| anyhow::anyhow!("cannot keep {what} for the session: {error}");
    let mut file = tempfile::Builder::new()
        .prefix("xxx-secret-")
        .tempfile()
        .map_err(cannot_keep)?;
    writeln!(file, "{secret}").map_err(cannot_keep)?;

    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_others_may_read_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("password");
        std::fs::write(&file, "a long password\nsecond line\n").unwrap();

        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let refused = read_secret(&SecretSource::File(file.clone()), "the local password");

        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let read = read_secret(&SecretSource::File(file), "the local password").unwrap();

        assert!(refused.unwrap_err().message.contains("chmod 600"));
        assert_eq!(*read, "a long password");
    }

    #[test]
    fn an_empty_first_line_gives_no_secret() {
        let refused = first_line("\nlater", "the PIN", "standard input").unwrap_err();

        assert_eq!(refused.message, "standard input gives no the PIN");
    }

    #[test]
    fn the_stdin_flag_wins_only_when_given() {
        let file = Some(PathBuf::from("/secret"));

        assert_eq!(source_of(true, &None), Some(SecretSource::Stdin));
        assert_eq!(
            source_of(false, &file),
            Some(SecretSource::File(PathBuf::from("/secret")))
        );
        assert_eq!(source_of(false, &None), None);
    }
}
