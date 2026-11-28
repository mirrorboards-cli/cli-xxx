//! `xxx card read`: the content of a card of an encrypted room, opened in the vault session of
//! who reads (in xx `wallet read_content_card`, which cli_wallet does not have). The flow is
//! `mirrornet_xxx_cli::card`.

use anyhow::Context;
use clap::{Args, Subcommand};
use mirrornet_xxx_cli::card::{self, ReadCardArguments};
use mirrornet_xxx_cli::node::NetworkArguments;

use crate::identity::PersonArgs;
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandResult, Outcome};
use crate::output::Format;
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;

pub const READ_EXAMPLES: &str = "Examples:
  xxx card read 1.27.3 umowa.pdf
  xxx card read 1.27.3 - --identity ai-payer --as ai-company-1";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Write the content of a card of an encrypted room to a file only you may read
    #[command(after_long_help = READ_EXAMPLES)]
    Read(ReadArguments),
}

impl Command {
    pub fn output_format(&self) -> Format {
        Format::Text
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    let Command::Read(arguments) = command;

    runtime.block_on(run_read(arguments))
}

#[derive(Debug, Args)]
pub struct ReadArguments {
    /// The card, 1.27.N
    #[arg(value_name = "CARD")]
    card: String,

    /// Where the content goes (0600), or - for standard output
    #[arg(value_name = "FILE")]
    file: String,

    #[command(flatten)]
    person: PersonArgs,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

async fn run_read(arguments: &ReadArguments) -> CommandResult {
    if arguments.person.identity.is_none() && !arguments.secrets.given_sources().is_empty() {
        return Err(anyhow::anyhow!(
            "a secret flag opens one vault: name the identity that reads with --identity"
        )
        .into());
    }

    let network = find_network(&arguments.network.network, &networks_file()?)?;
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let request = ReadCardArguments {
        card: arguments.card.clone(),
        file: arguments.file.clone(),
        identity: arguments.person.identity_path(&vaults_directory)?,
        acting_for: arguments.person.acting_for.clone(),
        network: NetworkArguments {
            network: arguments.network.network.clone(),
            description: network.as_runtime_network(),
        },
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    card::read_card(request, &sessions).await?;

    Ok(Outcome::Done)
}
