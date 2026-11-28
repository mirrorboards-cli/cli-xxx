//! The vault session a command signs with. A session is the process of the program that opened
//! the vault, today `xx`. xxx uses the running session whichever program opened it, and never
//! stops or restarts it (`xkeys_session::Client::connect_shared`, the rule of xkeys).
//!
//! A locked vault opens for the one command that needs it, and for no one else (the owner,
//! 2026-11-28): its session listens in a directory of this command only
//! (`xkeys_session::socket::command_directory`), which `vault unlock`, `vault list` and every other
//! program do not look in, and it locks when the command ends.

use std::ffi::OsString;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;

use xkeys_session::{Client, SessionLacksRequest, SessionNotRunning, SessionSocket};
use xkeys_xxx_cli::session::start_in_background;
use xkeys_xxx_cli::vault_sessions::VaultSessions;

use crate::secrets::{SecretSource, VaultSecretArgs};

use crate::outcome::{CommandError, ErrorCode};

/// The commands that open and lock a vault, named in errors.
const UNLOCK_COMMAND: &str = "xxx vault unlock";
const LOCK_COMMAND: &str = "xxx vault lock";

/// Connects to the running session of `vault`.
pub async fn connect(vault: &str) -> Result<Client, CommandError> {
    let socket = SessionSocket::of_vault(vault)?;

    Client::connect_shared(&socket).await.map_err(session_error)
}

/// The command error of a failure of the session: a locked vault and a session that does not
/// know a request have codes of their own, and say what the person does.
pub fn session_error(error: anyhow::Error) -> CommandError {
    if let Some(not_running) = error.downcast_ref::<SessionNotRunning>() {
        let vault = &not_running.vault;

        return CommandError::new(
            ErrorCode::VaultLocked,
            format!(
                "{not_running}; open it with `{UNLOCK_COMMAND} {vault}` and run the command again"
            ),
        );
    }

    if let Some(lacks) = error.downcast_ref::<SessionLacksRequest>() {
        let vault = &lacks.vault;

        return CommandError::new(
            ErrorCode::SessionOutdated,
            format!(
                "{lacks}; lock the vault (`{LOCK_COMMAND} {vault}`), open it again (`{UNLOCK_COMMAND} {vault}`) and run the command again"
            ),
        );
    }

    CommandError::from(error)
}

/// How long a session started for one command lives at most; the command locks it when it ends.
const ONE_COMMAND_LIFETIME: &str = "2h";

/// Whether a command started the session of its vault, so that it locks it when it is done.
pub struct OpenedForCommand {
    vault: String,
    started_here: bool,
}

/// The running session of `vault`, or, when the vault is locked, one started for this command
/// only, opened with the secret `secrets` gives or at the terminal (NX-11). Give the second value
/// to [`end_command_session`] when the command is done.
pub async fn command_session(
    vault: &str,
    secrets: &VaultSecretArgs,
) -> Result<(Client, OpenedForCommand), CommandError> {
    let socket = SessionSocket::of_vault(vault)?;

    let connected = Client::connect_shared(&socket).await;
    match connected {
        Ok(client) => {
            let opened = OpenedForCommand {
                vault: vault.to_owned(),
                started_here: false,
            };
            return Ok((client, opened));
        }
        Err(error) if error.is::<SessionNotRunning>() => {}
        Err(error) => {
            return Err(session_error(error));
        }
    }

    eprintln!("{vault}: locked; opening it for this command only");
    let directory = this_command_directory()?;
    let program = std::env::current_exe()
        .map_err(|error| anyhow::anyhow!("cannot find this program to open the vault: {error}"))?;
    let arguments = unlock_arguments(vault, secrets, directory);
    start_in_background(vault, &program, &arguments)?;

    let own_socket = SessionSocket::in_directory(directory, vault)?;
    let client = Client::connect_shared(&own_socket)
        .await
        .map_err(session_error)?;
    let opened = OpenedForCommand {
        vault: vault.to_owned(),
        started_here: true,
    };

    Ok((client, opened))
}

impl OpenedForCommand {
    /// Whether the command started the session, and so locks it when it is done.
    pub fn started_here(&self) -> bool {
        self.started_here
    }
}

/// Locks the session when the command started it; a session that was running stays.
pub async fn end_command_session(opened: OpenedForCommand) {
    if !opened.started_here {
        return;
    }

    lock_again(&opened.vault).await;
    remove_empty_command_directory();
}

/// Removes this command's directory of sessions when its last session locked; one that still
/// holds a session stays.
fn remove_empty_command_directory() {
    if let Some(directory) = xkeys_session::socket::command_directory() {
        let _ = std::fs::remove_dir(directory);
    }
}

/// Locks the session of `vault` that a command started, saying how that went.
pub async fn lock_again(vault: &str) {
    let stopped = async {
        let socket = SessionSocket::of_vault(vault)?;
        let mut client = Client::connect_shared(&socket).await?;

        client.stop().await
    };

    match stopped.await {
        Ok(()) => eprintln!("{vault}: locked again"),
        Err(error) => {
            eprintln!("{vault} did not lock ({error:#}); xxx vault lock {vault} locks it")
        }
    }
}

/// The directory of the sessions this command opens for itself: made once, `0700`, beside the
/// shared sessions (`~/.xkeys/command-…` next to `~/.xkeys/sessions`), so that the socket's path
/// stays short and no other program looks in it. Each session takes its socket away when it locks,
/// and [`end_command_session`] the directory once it is empty.
fn this_command_directory() -> Result<&'static Path, CommandError> {
    if let Some(directory) = xkeys_session::socket::command_directory() {
        return Ok(xkeys_session::socket::use_command_directory(directory));
    }

    let shared = xkeys_session::socket::default_directory()?;
    let beside_the_shared = shared
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", shared.display()))?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(beside_the_shared)
        .map_err(|error| {
            anyhow::anyhow!("cannot create {}: {error}", beside_the_shared.display())
        })?;

    let made = tempfile::Builder::new()
        .prefix("command-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in(beside_the_shared)
        .map_err(|error| {
            anyhow::anyhow!("cannot make the directory of this command's sessions: {error}")
        })?;
    // Kept past this function: the sessions of this command listen in it.
    let directory = made.keep();

    Ok(xkeys_session::socket::use_command_directory(directory))
}

/// `vault unlock <VAULT> --for <LIFETIME> [secret flag] --serve-in-background --serve-for-command
/// <DIR>`: the session of one command, which reads the secret itself and listens in `directory`.
fn unlock_arguments(vault: &str, secrets: &VaultSecretArgs, directory: &Path) -> Vec<OsString> {
    let mut words: Vec<OsString> = vec![
        "vault".into(),
        "unlock".into(),
        vault.into(),
        "--for".into(),
        ONE_COMMAND_LIFETIME.into(),
    ];

    for (secret, source) in secrets.given_sources() {
        match source {
            SecretSource::Stdin => words.push(format!("{}-stdin", secret.flag()).into()),
            SecretSource::File(file) => {
                words.push(format!("{}-file", secret.flag()).into());
                words.push(file.into_os_string());
            }
        }
    }
    words.push("--serve-in-background".into());
    words.push("--serve-for-command".into());
    words.push(directory.into());

    words
}

/// The vault sessions of a command: the running session, else one for this command only, opened
/// with the secret flags and locked when the flow is done with it.
pub struct CommandSessions<'a> {
    pub secrets: &'a VaultSecretArgs,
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
        remove_empty_command_directory();
    }
}
