//! `xxx stack env [PATH]`: the variables of a group's Pulumi calls as shell exports, for
//! `eval "$(xxx stack env …)"` and a plain `pulumi` in a stack's directory. They include the
//! passphrase and the state backend's keys.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::Args;
use serde::Serialize;
use xstacks_xxx_cli::environment::{environment, export_line};
use xstacks_xxx_cli::target::Target;

use super::{PassphraseKeyArgs, path_or_here};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};

pub const EXAMPLES: &str = "Examples:
  eval \"$(xxx stack env mirrornet-platform-xsystem --identity infra)\"
  xxx stack env . --identity infra -o json";

#[derive(Debug, Args)]
pub struct Arguments {
    /// A directory of the platform: a stack or a group takes its group, the root the state
    /// backend; without it, the current directory
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,

    #[command(flatten)]
    key: PassphraseKeyArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Environment {
    variables: BTreeMap<String, String>,
}

pub(super) fn run(arguments: &Arguments) -> CommandResult {
    let path = path_or_here(arguments.path.as_deref())?;
    let target = Target::of_path(&path)?;
    let session = arguments.key.unlock(&target.platform)?;

    let variables = environment(&session, &target)?;

    match arguments.output.format {
        Format::Json => {
            let variables = variables
                .into_iter()
                .map(|variable| (variable.name, variable.value))
                .collect();

            print_json(&Environment { variables })?;
        }
        Format::Text => {
            for variable in &variables {
                println!("{}", export_line(variable));
            }
        }
    }

    Ok(Outcome::Done)
}
