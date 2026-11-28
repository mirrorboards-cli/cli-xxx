//! `xxx mirrorboard …`: mirrorboard instances. Infra deploys them; the owners of their resources
//! sign their parts with `xxx deployment sign`. The flows are `mirrorboard_xxx_cli`, on the
//! provider's library.

mod ci;
mod deploy;

use anyhow::Context;
use clap::Subcommand;

use crate::outcome::CommandResult;
use crate::output::Format;

use self::deploy::{DEPLOY_EXAMPLES, DeployArguments, deploy};

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Deploy an instance: infra's identity runs it, and its owners sign what infra may not
    ///
    /// With text, Pulumi's own output comes first, as Pulumi prints it, and the signatures on the
    /// chain under it; -o json and -o markdown carry no output of Pulumi.
    #[command(after_long_help = DEPLOY_EXAMPLES)]
    Deploy(DeployArguments),

    /// Set an instance up to deploy from GitHub Actions
    #[command(subcommand, disable_help_subcommand = true)]
    Ci(ci::Command),
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Deploy(arguments) => arguments.error_format(),
            Self::Ci(command) => command.output_format(),
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    // Several threads: Pulumi runs as a child process while its proposals are followed.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Deploy(arguments) => runtime.block_on(deploy(arguments)),
        Command::Ci(command) => runtime.block_on(ci::run(command)),
    }
}
