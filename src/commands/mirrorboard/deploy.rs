//! `xxx mirrorboard deploy [PATH] --identity <IDENTITY>`: a run of an instance's deployment, or
//! with `--preview` what it would do. A deployment whose proposals wait for their owners ends
//! with the exit status 3.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Args, ValueEnum};
use mirrorboard_xxx_cli::chain::{Network, Node};
use mirrorboard_xxx_cli::deploy::{DeployRequest, DeploySigning, Ended, parse_wait};
use mirrorboard_xxx_cli::output::OutputFormat;

use crate::identity::{ActingIdentityArgs, acting_line, find_acting_identity};
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandResult, Outcome};
use crate::output::Format;
use crate::secrets::VaultSecretArgs;
use crate::session::{command_session, end_command_session, session_error};

pub const DEPLOY_EXAMPLES: &str = "Examples:
  xxx mirrorboard deploy . --identity infra --preview
  xxx mirrorboard deploy . --identity infra --wait 2m --github
  xxx mirrorboard deploy --identity infra --preview -o markdown";

/// The formats of `mirrorboard deploy`: text, json, and markdown, the pull request comment of a
/// preview (a named exception).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum DeployFormat {
    /// Lines for people
    #[default]
    Text,
    /// One JSON object on standard output
    Json,
    /// With --preview: the pull request comment, the signatures the deployment will ask for
    Markdown,
}

#[derive(Debug, Args)]
pub struct DeployArguments {
    /// The instance's program directory (Pulumi.yaml); without it, the current directory
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,

    #[command(flatten)]
    identity: ActingIdentityArgs,

    /// The stack; without it, the only Pulumi.<stack>.yaml there
    #[arg(long, value_name = "NAME")]
    stack: Option<String>,

    /// How long a resource waits for its owner's signature when the program sets no
    /// customTimeouts, e.g. 1m
    #[arg(long, value_name = "DURATION", default_value = "10m", value_parser = parse_wait)]
    wait: Duration,

    /// Show what would change, and change nothing
    ///
    /// Shows whose signatures the deployment would wait for; files no proposal, deploys and
    /// commits nothing.
    #[arg(long)]
    preview: bool,

    /// The XSystem that keeps the deployment, e.g. xsystem.acta.network; without it, the
    /// network's
    #[arg(long, value_name = "HOST")]
    xsystem: Option<String>,

    /// Also report to GitHub Actions: a summary in $GITHUB_STEP_SUMMARY and result and code in
    /// $GITHUB_OUTPUT
    #[arg(long)]
    github: bool,

    /// Run only when an owner decided a proposal of this deployment since its last run
    #[arg(long, conflicts_with = "preview")]
    only_when_signed: bool,

    /// Also sign as every identity whose vault is unlocked on this computer, and say which signed
    ///
    /// Without it only --identity signs: whatever an owner signs is proposed, and the owner signs
    /// it with xxx deployment sign, even while the owner's vault is unlocked here.
    #[arg(long)]
    auto_sign_with_unlocked_identities: bool,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = DeployFormat::Text,
        help_heading = "Output"
    )]
    format: DeployFormat,
}

impl DeployArguments {
    /// The format an error is shown in: one JSON object with json, text otherwise.
    pub(super) fn error_format(&self) -> Format {
        match self.format {
            DeployFormat::Json => Format::Json,
            DeployFormat::Text | DeployFormat::Markdown => Format::Text,
        }
    }
}

pub(super) async fn deploy(arguments: &DeployArguments) -> CommandResult {
    if arguments.format == DeployFormat::Markdown && !arguments.preview {
        return Err(anyhow::anyhow!("-o markdown is the pull request comment of --preview").into());
    }

    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let infra = find_acting_identity(&arguments.identity, &vaults_directory)?;
    eprintln!("{}", acting_line(&infra, None));

    let network_name = &arguments.network.network;
    let network = find_network(network_name, &networks_file()?)?;
    let xsystem = match &arguments.xsystem {
        Some(host) => format!("https://{}", host.trim_start_matches("https://")),
        None => network.service_url(network_name, "xsystem")?.to_owned(),
    };

    let directory = match &arguments.path {
        Some(path) => path.clone(),
        None => std::env::current_dir().context("the current directory is unreadable")?,
    };
    let output = match arguments.format {
        DeployFormat::Text => OutputFormat::Text,
        DeployFormat::Json => OutputFormat::Json,
        DeployFormat::Markdown => OutputFormat::Markdown,
    };

    let request = DeployRequest {
        directory,
        vault: infra.vault.clone(),
        identity: infra.identity.label.clone(),
        stack: arguments.stack.clone(),
        wait: arguments.wait,
        preview: arguments.preview,
        xsystem,
        github: arguments.github,
        only_when_signed: arguments.only_when_signed,
        signing: match arguments.auto_sign_with_unlocked_identities {
            true => DeploySigning::UnlockedIdentities,
            false => DeploySigning::InfraOnly,
        },
        network: Network {
            name: network_name.clone(),
            node: Node {
                url: network.chain.node.clone(),
                chain_id: network.chain.id.clone(),
            },
        },
        output,
    };

    // The session opens only once the run is ready to sign; the command locks it afterwards
    // when it started it.
    let mut opened_for_command = None;
    let open_session = async || {
        let (client, opened) = command_session(&infra.vault, &arguments.secrets)
            .await
            .map_err(|error| anyhow::anyhow!(error.message))?;
        opened_for_command = Some(opened);

        Ok(client)
    };
    let ended = mirrorboard_xxx_cli::deploy::deploy(&request, open_session).await;
    if let Some(opened) = opened_for_command {
        end_command_session(opened).await;
    }

    match ended.map_err(session_error)? {
        Ended::Done => Ok(Outcome::Done),
        Ended::Waiting => Ok(Outcome::WaitingForOthers),
    }
}
