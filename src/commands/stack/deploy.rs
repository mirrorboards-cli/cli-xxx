//! `xxx stack deploy <PATH>`: the stacks of a directory deployed in their order, between their
//! group's hooks, committed and pushed; with `--preview` what that would change. A group with
//! `confirm: true` shows each stack's changes and asks for its name at the terminal; `--yes`
//! deploys without asking.

use std::path::PathBuf;

use clap::Args;
use xstacks_xxx_cli::deploy::{Report, summary_line};
use xstacks_xxx_cli::target::Target;

use super::PassphraseKeyArgs;
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::terminal::{self, YesArgs};

pub const EXAMPLES: &str = "Examples:
  xxx stack deploy . --identity infra --preview
  xxx stack deploy mirrornet-platform-xsystem --identity infra
  xxx stack deploy . --slot-password-file ~/.config/paper --yes -o json";

#[derive(Debug, Args)]
pub struct Arguments {
    /// A directory of the platform: a stack (Pulumi.yaml), a group (deploy.yaml) or the
    /// platform's root (platform.yaml)
    #[arg(value_name = "PATH")]
    path: PathBuf,

    #[command(flatten)]
    key: PassphraseKeyArgs,

    /// Show what would change, and change nothing
    ///
    /// Runs no hook, creates no stack and commits nothing; a stack never deployed is reported as
    /// such.
    #[arg(long, conflicts_with = "yes")]
    preview: bool,

    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

pub(super) fn run(arguments: &Arguments) -> CommandResult {
    let target = Target::of_path(&arguments.path)?;

    let asks = !arguments.preview && !arguments.yes.yes;
    let confirming_group = target.group_that_confirms();
    if let Some(group) = confirming_group
        && asks
        && !terminal::is_interactive()
    {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            format!(
                "{} asks to confirm each stack's changes, and there is no terminal to ask at; --yes deploys without asking",
                group.name
            ),
        ));
    }

    let session = arguments.key.unlock(&target.platform)?;

    if arguments.preview {
        let report = xstacks_xxx_cli::deploy::preview(&session, &target)?;

        return finish_preview(&report, arguments.output.format);
    }

    let report = xstacks_xxx_cli::deploy::deploy(&session, &target, arguments.yes.yes)?;
    print_report(&report, arguments.output.format)?;

    Ok(Outcome::Done)
}

/// The preview's report; a stack whose preview failed fails the command, and with `-o json` the
/// error is then the one object printed.
fn finish_preview(report: &Report, format: Format) -> CommandResult {
    let failures = report.failures();

    let text_or_done = format == Format::Text || failures.is_empty();
    if text_or_done {
        print_report(report, format)?;
    }

    if !failures.is_empty() {
        let refusal = anyhow::anyhow!("the preview failed for {}", failures.join("; "));
        return Err(refusal.into());
    }

    Ok(Outcome::Done)
}

fn print_report(report: &Report, format: Format) -> Result<(), CommandError> {
    match format {
        Format::Json => print_json(report)?,
        Format::Text => {
            for stack in &report.stacks {
                println!("{}", summary_line(stack));
            }
        }
    }

    Ok(())
}
