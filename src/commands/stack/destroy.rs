//! `xxx stack destroy <PATH>`: the stacks of a directory destroyed, the last one first, after the
//! person types what goes: the platform's name, the group, or `<group>/<stack>`. A stack's
//! directory destroys that stack alone, which then comes out of its `deploy.yaml` by hand.
//! Protected resources stop it, unless `--unprotect` lifts their protection first.

use std::path::PathBuf;

use clap::Args;
use serde::Serialize;
use xstacks_xxx_cli::destroy::{ProtectedResources, confirmation_word};
use xstacks_xxx_cli::target::Target;

use super::PassphraseKeyArgs;
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::terminal::{YesArgs, confirm_by_typing};

pub const EXAMPLES: &str = "Examples:
  xxx stack destroy mirrornet-platform-xsystem/xsystem-db --identity infra
  xxx stack destroy . --identity infra --yes
  xxx stack destroy mirrornet-platform-xsystem/xsystem-db --unprotect --identity infra";

#[derive(Debug, Args)]
pub struct Arguments {
    /// A directory of the platform: a stack (Pulumi.yaml), a group (deploy.yaml) or the
    /// platform's root (platform.yaml)
    #[arg(value_name = "PATH")]
    path: PathBuf,

    #[command(flatten)]
    key: PassphraseKeyArgs,

    /// Destroy protected resources too, such as namespaces and databases, lifting their
    /// protection first
    #[arg(long)]
    unprotect: bool,

    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Destroyed {
    platform: String,
    destroyed: String,
}

pub(super) fn run(arguments: &Arguments) -> CommandResult {
    let target = Target::of_path(&arguments.path)?;
    let word = confirmation_word(&target)?;

    let protected = match arguments.unprotect {
        true => ProtectedResources::Destroyed,
        false => ProtectedResources::Kept,
    };
    let platform = target.platform.name();
    let consequence = match protected {
        ProtectedResources::Kept => format!("This destroys every resource of {word} on {platform}"),
        ProtectedResources::Destroyed => {
            format!("This destroys every resource of {word} on {platform}, the protected ones too")
        }
    };
    confirm_by_typing(&consequence, &word, &arguments.yes)?;

    let session = arguments.key.unlock(&target.platform)?;
    xstacks_xxx_cli::destroy::destroy(&session, &target, protected)?;

    let destroyed = Destroyed {
        platform: target.platform.name().to_owned(),
        destroyed: word,
    };
    match arguments.output.format {
        Format::Json => print_json(&destroyed)?,
        Format::Text => println!(
            "Destroyed {} on {}.",
            destroyed.destroyed, destroyed.platform
        ),
    }

    Ok(Outcome::Done)
}
