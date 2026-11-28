//! What a command comes to. A command returns it as a value, and `command_line` turns it into
//! the exit code: 0 done, 1 failed, 3 waiting for others. Clap ends a mistyped command with 2
//! before any command runs. No exit code is guessed from the type of an error.

use std::process::ExitCode;

use serde::Serialize;

/// The exit code of a command that failed.
pub const EXIT_FAILED: u8 = 1;

/// The exit code of a command that waits for others, e.g. for signatures.
pub const EXIT_WAITING_FOR_OTHERS: u8 = 3;

/// What a command that did not fail came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The command has printed what waits, e.g. for whose signatures.
    WaitingForOthers,
}

impl Outcome {
    pub fn exit_code(self) -> ExitCode {
        match self {
            Self::Done => ExitCode::SUCCESS,
            Self::WaitingForOthers => ExitCode::from(EXIT_WAITING_FOR_OTHERS),
        }
    }
}

pub type CommandResult = Result<Outcome, CommandError>;

/// Why a command failed: `message` for people, `code` for programs. With `-o json` both go to
/// standard output as `{"error": {"code": "…", "message": "…"}}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError {
    pub code: ErrorCode,
    pub message: String,
}

/// The error codes of xxx, in English and snake_case on the line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// A failure without a code of its own; the message says what failed.
    Failed,
    /// A question has no answer: no terminal to ask at, and no flag gave the answer.
    AnswerNeeded,
    IdentityNotFound,
    /// A read without `--identity` matches more than one identity.
    IdentityAmbiguous,
    VaultNotFound,
    /// The identity's name is in more than one vault, and `--vault` names none.
    VaultAmbiguous,
    /// No session runs for the vault.
    VaultLocked,
    /// The vault's session was opened by a program that does not know a request of xxx.
    SessionOutdated,
    NetworkNotFound,
    /// A followed deployment ended because an owner refused a proposal of it.
    DeploymentRefused,
    /// A followed deployment ended because infra withdrew what was left to sign.
    DeploymentWithdrawn,
    /// A followed deployment ended because its run failed.
    RunFailed,
    /// `xxx board`: the server is no `http://…` or `https://…` origin.
    InvalidServer,
    /// `xxx board`: the server's contract has no router of the XBoard named.
    #[serde(rename = "xboard_not_found")]
    XBoardNotFound,
    /// `xxx board`: the words name no operation and no group of the XBoard.
    OperationNotFound,
    /// `xxx board`: the words name operations of more than one transport.
    OperationAmbiguous,
    /// `xxx board`: a field is unknown, missing or of the wrong type.
    InvalidParameter,
    /// `xxx board`: the operation takes a signed request and no identity is named.
    IdentityRequired,
    /// `xxx board`: the operation's input is of a shape xxx does not send.
    Unsupported,
    /// `xxx board`: the server refused, with its own code: the `context` of its `ServerError`,
    /// e.g. `role_too_low`, else its `error_type`. Written as the code itself.
    #[serde(untagged)]
    Server(String),
}

impl CommandError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// The error as one JSON object on one line, for `-o json`: a command that prints one object
    /// per line, as with `--watch`, ends with it as one more line.
    pub fn to_json(&self) -> String {
        let object = serde_json::json!({
            "error": {
                "code": self.code,
                "message": self.message,
            },
        });

        serde_json::to_string(&object).expect("an error is always JSON")
    }
}

/// A failure of a library or of a program xxx runs: the code is `failed`, and the message keeps
/// the whole chain of causes.
impl From<anyhow::Error> for CommandError {
    fn from(error: anyhow::Error) -> Self {
        Self::new(ErrorCode::Failed, format!("{error:#}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_in_json_is_one_object_on_one_line_with_its_code_and_message() {
        let error = CommandError::new(ErrorCode::VaultLocked, "the vault releases is locked");

        let written = error.to_json();
        let object: serde_json::Value = serde_json::from_str(&written).unwrap();

        assert!(!written.contains('\n'), "one line: {written}");
        assert_eq!(
            object,
            serde_json::json!({
                "error": {
                    "code": "vault_locked",
                    "message": "the vault releases is locked",
                },
            })
        );
    }

    #[test]
    fn a_code_of_a_server_is_written_as_it_came() {
        let error = CommandError::new(ErrorCode::Server("role_too_low".to_owned()), "refused");

        let object: serde_json::Value = serde_json::from_str(&error.to_json()).unwrap();

        assert_eq!(object["error"]["code"], "role_too_low");
    }

    #[test]
    fn a_library_failure_keeps_its_causes() {
        let failure = anyhow::anyhow!("connection refused").context("cannot reach GitHub");

        let error = CommandError::from(failure);

        assert_eq!(error.code, ErrorCode::Failed);
        assert_eq!(error.message, "cannot reach GitHub: connection refused");
    }
}
