//! `xxx stack configure <PATH>`: the stacks of a directory get the configuration their group's
//! `deploy.yaml` asks for. Missing stacks are created and only missing values are asked for, at
//! the terminal, and set keys only when `--change` names them; what is written is committed and
//! pushed. `--values <FILE>` gives values beforehand, so no terminal is needed; without either a
//! missing value is an error. `--preview` reports what is missing.

use std::collections::HashMap;
use std::path::PathBuf;

use clap::Args;
use mirrorboards_xstacks::library::{ConfigureOptions, ensure_asked};
use serde::Serialize;
use xstacks_xxx_cli::configure::read_values;
use xstacks_xxx_cli::target::Target;

use super::PassphraseKeyArgs;
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};

pub const EXAMPLES: &str = "Examples:
  xxx stack configure . --identity infra --preview
  xxx stack configure mirrornet-platform-xsystem --values ~/xsystem.yaml --identity infra
  xxx stack configure mirrornet-platform-xsystem --change admin:email --identity infra";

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
    /// Reports which values are missing; creates no stack and asks nothing.
    #[arg(long)]
    preview: bool,

    /// Ask again for this key, though it is set, in every stack of the path that has it; can be
    /// given more than once
    #[arg(long, value_name = "KEY")]
    change: Vec<String>,

    /// The values to set, from a YAML file of keys and values only you may read, such as
    /// `admin:email: ops@mirrorboards.network`; a missing value not in it is asked for at the
    /// terminal
    #[arg(long, value_name = "FILE")]
    values: Option<PathBuf>,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

/// What `-o json` prints once every value is there.
#[derive(Debug, Serialize)]
struct Configured {
    platform: String,
    groups: Vec<String>,
    preview: bool,
}

pub(super) fn run(arguments: &Arguments) -> CommandResult {
    let target = Target::of_path(&arguments.path)?;
    let values = match &arguments.values {
        Some(file) => read_values(file)?,
        None => HashMap::new(),
    };

    // A key no stack asks for is refused before the passphrase opens.
    ensure_asked(&target.groups, &arguments.change)?;
    let mut value_keys: Vec<String> = values.keys().cloned().collect();
    value_keys.sort();
    ensure_asked(&target.groups, &value_keys)?;

    let session = arguments.key.unlock(&target.platform)?;

    let options = ConfigureOptions {
        check: arguments.preview,
        change: arguments.change.clone(),
        values,
    };
    xstacks_xxx_cli::configure::configure(&session, &target, &options)?;

    let configured = Configured {
        platform: target.platform.name().to_owned(),
        groups: target
            .groups
            .iter()
            .map(|group| group.name.clone())
            .collect(),
        preview: arguments.preview,
    };
    match arguments.output.format {
        Format::Json => print_json(&configured)?,
        Format::Text => println!(
            "{}: every value of {} is there",
            configured.platform,
            configured.groups.join(", ")
        ),
    }

    Ok(Outcome::Done)
}
