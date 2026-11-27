//! `xxx stack lock delete <STACK>`: removes the lock a Pulumi run left on a stack's state when it
//! stopped before releasing it, such as when the network dropped while it saved. Only when no
//! run of the stack is going on any computer: two runs at once corrupt its state.

use std::path::PathBuf;

use clap::{Args, Subcommand};
use serde::Serialize;
use xstacks_xxx_cli::target::Target;

use super::PassphraseKeyArgs;
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::terminal::{YesArgs, confirm_by_typing};

pub const DELETE_EXAMPLES: &str = "Examples:
  xxx stack lock delete mirrornet-platform-xsystem/xsystem-db --identity infra";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Remove the lock a run left on a stack's state when it stopped before releasing it
    #[command(after_long_help = DELETE_EXAMPLES)]
    Delete(DeleteArguments),
}

impl Command {
    pub(super) fn output_format(&self) -> Format {
        match self {
            Self::Delete(arguments) => arguments.output.format,
        }
    }
}

#[derive(Debug, Args)]
pub struct DeleteArguments {
    /// The stack's directory, where its Pulumi.yaml is
    #[arg(value_name = "STACK")]
    stack: PathBuf,

    #[command(flatten)]
    key: PassphraseKeyArgs,

    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Unlocked {
    platform: String,
    stack: String,
}

pub(super) fn run(command: &Command) -> CommandResult {
    match command {
        Command::Delete(arguments) => delete(arguments),
    }
}

fn delete(arguments: &DeleteArguments) -> CommandResult {
    let target = Target::of_path(&arguments.stack)?;
    let locked = xstacks_xxx_cli::lock::locate(&target)?;

    let consequence = format!(
        "This removes the lock of {}; do it only when no run of it is going on any computer",
        locked.path
    );
    confirm_by_typing(&consequence, &locked.path, &arguments.yes)?;

    let session = arguments.key.unlock(&target.platform)?;
    xstacks_xxx_cli::lock::delete(&session, &locked)?;

    let unlocked = Unlocked {
        platform: target.platform.name().to_owned(),
        stack: locked.path.clone(),
    };
    match arguments.output.format {
        Format::Json => print_json(&unlocked)?,
        Format::Text => println!("Removed the lock of {}.", unlocked.stack),
    }

    Ok(Outcome::Done)
}
