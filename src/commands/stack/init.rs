//! `xxx stack init <PATH> --identity <IDENTITY>`: a platform prepared on this computer. A platform
//! without slots gets a new passphrase in the identity's XKeys slot alone; a platform with slots
//! must open with it. Then the state backend and the cluster's kubectl context are checked.

use std::path::PathBuf;

use clap::Args;
use mirrorboards_xstacks::library::{Platform, root_above};

use super::{find_identity, vault_identity};
use crate::identity::{ActingIdentityArgs, acting_line};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::VaultSecretArgs;
use crate::session::{CommandSessions, session_error};

pub const EXAMPLES: &str = "Examples:
  xxx stack init . --identity infra
  xxx stack init ~/platforms/mirrornet --identity infra --local-password-stdin";

#[derive(Debug, Args)]
pub struct Arguments {
    /// The platform's root (platform.yaml) or a directory in it
    #[arg(value_name = "PATH")]
    path: PathBuf,

    #[command(flatten)]
    identity: ActingIdentityArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

pub(super) fn run(arguments: &Arguments) -> CommandResult {
    let found = find_identity(
        &arguments.identity.identity,
        arguments.identity.vault.as_deref(),
    )?;
    eprintln!("{}", acting_line(&found, None));
    let who = vault_identity(&found)?;

    let path = arguments
        .path
        .canonicalize()
        .map_err(|error| anyhow::anyhow!("{} does not exist: {error}", arguments.path.display()))?;
    let Some(root) = root_above(&path) else {
        let refusal = anyhow::anyhow!(
            "{} is in no platform: no platform.yaml in it or above it",
            path.display()
        );
        return Err(refusal.into());
    };
    let platform = Platform::load(&root)?;

    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };
    let report = xstacks_xxx_cli::init::init(&platform, &who, &sessions).map_err(session_error)?;

    if arguments.output.format == Format::Json {
        print_json(&report)?;
        return Ok(Outcome::Done);
    }

    let passphrase = match report.created {
        true => "created now",
        false => "opens here",
    };
    println!("{}: the passphrase {passphrase}", report.platform);
    println!("slots: {}", report.slots.join(", "));

    if report.next.is_empty() {
        println!(
            "Ready: xxx stack deploy {} deploys every group.",
            platform.root.display()
        );
        return Ok(Outcome::Done);
    }

    println!("Next:");
    for step in &report.next {
        println!("  {step}");
    }

    Ok(Outcome::Done)
}
