//! The vault session a command signs with. A session is the process of the program that opened
//! the vault, today `xx`. xxx uses the running session whichever program opened it, and never
//! stops or restarts it (`xkeys_session::Client::connect_shared`, the rule of xkeys).

use xkeys_session::{Client, SessionLacksRequest, SessionNotRunning, SessionSocket};

use crate::outcome::{CommandError, ErrorCode};

/// The commands that open and lock a vault, named in errors. They are those of `xx` until
/// `xxx vault unlock` and `xxx vault lock` exist.
const UNLOCK_COMMAND: &str = "xx vault unlock";
const LOCK_COMMAND: &str = "xx vault lock";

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
