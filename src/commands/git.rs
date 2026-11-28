//! `xxx git …`: plain git and files on rooms' encrypted repositories. `list` and `upload` work
//! without a clone; `clone` and `install` make plain git work with rooms; `retain` and
//! `objects fetch` work in a clone, as the person its git config names. The hidden
//! `remote-helper` and `filter-process` are what git starts. The flows are `xgit_xxx_cli`.

use std::path::PathBuf;

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use xgit_xxx_cli::list::RoomFile;
use xgit_xxx_cli::options::{RoomOptions, size_text};
use xgit_xxx_cli::upload::OutputFormat;
use xgit_xxx_cli::{clone, filter_process, in_repository, install, list, upload};

use crate::identity::PersonArgs;
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_columns};
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;

/// The name git starts the helper by, for `xgit://` remotes; `xxx git install` links it to xxx.
pub const HELPER_PROGRAM: &str = install::HELPER_NAME;

pub const LIST_EXAMPLES: &str = "Examples:
  xxx git list acta-network/archive
  xxx git list acta-network/archive recordings/ -o name";

pub const UPLOAD_EXAMPLES: &str = "Examples:
  xxx git upload acta-network/archive umowa.pdf --to contracts
  xxx git upload acta-network/archive recordings/ --message 'Recordings of November'";

pub const CLONE_EXAMPLES: &str = "Examples:
  xxx git clone acta-network/archive
  xxx git clone 1.24.12 archive --skip-content";

pub const INSTALL_EXAMPLES: &str = "Examples:
  xxx git install";

pub const RETAIN_EXAMPLES: &str = "Examples:
  xxx git retain
  xxx git retain upstream";

pub const OBJECTS_FETCH_EXAMPLES: &str = "Examples:
  xxx git objects fetch
  xxx git objects fetch recordings/2026-11.mp4";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List the files of a branch of a room's repository, with the sizes XGit stores
    #[command(after_long_help = LIST_EXAMPLES)]
    List(ListArguments),

    /// Upload files into a room's repository, as one commit
    #[command(after_long_help = UPLOAD_EXAMPLES)]
    Upload(UploadArguments),

    /// Clone a room's repository; plain git works in it as the identity it remembers
    #[command(after_long_help = CLONE_EXAMPLES)]
    Clone(CloneArguments),

    /// Make plain git work with rooms: git-remote-xgit as a link to xxx, and the large-file
    /// filter in the global git config
    ///
    /// The link points to one program at a time; this command turns it from xx to xxx.
    #[command(after_long_help = INSTALL_EXAMPLES)]
    Install,

    /// Send the list of content objects live in the room's branches; the server deletes the
    /// others 30 days later
    #[command(after_long_help = RETAIN_EXAMPLES)]
    Retain(RetainArguments),

    /// Content objects of large files
    #[command(subcommand, disable_help_subcommand = true)]
    Objects(ObjectsCommand),

    /// The remote helper git starts for xgit:// remotes
    #[command(hide = true)]
    RemoteHelper(RemoteHelperArguments),

    /// The large-file filter git starts as filter.xgit.process
    #[command(hide = true)]
    FilterProcess,
}

#[derive(Debug, Subcommand)]
pub enum ObjectsCommand {
    /// Replace the pointers in the working tree with their content; the whole repository without
    /// paths
    #[command(after_long_help = OBJECTS_FETCH_EXAMPLES)]
    Fetch(ObjectsFetchArguments),
}

/// The room and who acts, as list, upload and clone take them.
#[derive(Debug, Args)]
pub struct RoomArgs {
    /// The room: 1.24.N, or <OWNER>/<NAME> as the chain names it, e.g. acta-network/archive
    #[arg(value_name = "ROOM")]
    room: String,

    #[command(flatten)]
    person: PersonArgs,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

impl RoomArgs {
    fn options(&self) -> Result<RoomOptions, CommandError> {
        if self.person.identity.is_none() && !self.secrets.given_sources().is_empty() {
            return Err(anyhow::anyhow!(
                "a secret flag opens one vault: name the identity that acts with --identity"
            )
            .into());
        }

        let network_name = &self.network.network;
        let network = find_network(network_name, &networks_file()?)?;
        let vaults_directory = xkeys_session::vaults::default_directory()?;

        Ok(RoomOptions {
            room: self.room.clone(),
            identity: self.person.identity_path(&vaults_directory)?,
            acting_for: self.person.acting_for.clone(),
            network_name: network_name.clone(),
            network: network.as_runtime_network(),
        })
    }

    fn sessions(&self) -> CommandSessions<'_> {
        CommandSessions {
            secrets: &self.secrets,
        }
    }
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::List(arguments) => match arguments.format {
                ListOutput::Json => Format::Json,
                ListOutput::Text | ListOutput::Name => Format::Text,
            },
            Self::Upload(arguments) => arguments.output.format,
            _ => Format::Text,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    // The filter and the helper serve git on their own runtimes, the install needs none.
    match command {
        Command::FilterProcess => {
            filter_process::run(runtime_network).map_err(anyhow::Error::msg)?;

            return Ok(Outcome::Done);
        }
        Command::RemoteHelper(arguments) => {
            xgit_xxx_cli::serve_remote_helper(&arguments.address, runtime_network)?;

            return Ok(Outcome::Done);
        }
        Command::Install => {
            install::run()?;

            return Ok(Outcome::Done);
        }
        _ => {}
    }

    // One thread: the chain's connection stays on this runtime while git works.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    runtime.block_on(run_room_command(command))
}

async fn run_room_command(command: &Command) -> CommandResult {
    match command {
        Command::List(arguments) => run_list(arguments).await,
        Command::Upload(arguments) => run_upload(arguments).await,
        Command::Clone(arguments) => run_clone(arguments).await,
        Command::Retain(arguments) => run_retain(arguments).await,
        Command::Objects(ObjectsCommand::Fetch(arguments)) => run_objects_fetch(arguments).await,
        Command::Install | Command::RemoteHelper(_) | Command::FilterProcess => {
            Err(anyhow::anyhow!("this command runs without the async runtime").into())
        }
    }
}

/// The network a clone's `git config xx.network` names, as xxx knows its networks: for the helper
/// and the filter, which git starts without flags.
fn runtime_network(name: &str) -> anyhow::Result<cli_runtime::config::Network> {
    let file = networks_file().map_err(|error| anyhow::anyhow!(error.message))?;
    let network = find_network(name, &file).map_err(|error| anyhow::anyhow!(error.message))?;

    Ok(network.as_runtime_network())
}

/// The helper as git starts it, `git-remote-xgit <REMOTE> <ADDRESS>`: xxx started under that
/// name, by the link `xxx git install` puts beside it. Standard output belongs to git's protocol.
pub fn serve_as_git_remote_helper() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().collect();
    let Some(address) = arguments.get(2) else {
        eprintln!("usage: {HELPER_PROGRAM} <remote> <address>; git runs it for xgit:// remotes");

        return std::process::ExitCode::FAILURE;
    };

    match xgit_xxx_cli::serve_remote_helper(address, runtime_network) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fatal: xxx git: {error:#}");

            std::process::ExitCode::FAILURE
        }
    }
}

// xxx git list

/// The formats of `git list` (NX-9 for a list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum ListOutput {
    /// Columns for people
    #[default]
    Text,
    /// The paths only, one per line
    Name,
    /// One JSON object with the files
    Json,
}

#[derive(Debug, Args)]
pub struct ListArguments {
    #[command(flatten)]
    room: RoomArgs,

    /// Only the files under this path
    #[arg(value_name = "PATH")]
    path: Option<String>,

    /// The branch
    #[arg(long, value_name = "NAME", default_value = "main")]
    branch: String,

    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = ListOutput::Text,
        help_heading = "Output"
    )]
    format: ListOutput,
}

async fn run_list(arguments: &ListArguments) -> CommandResult {
    let request = list::Arguments {
        room: arguments.room.options()?,
        path: arguments.path.clone(),
        branch: arguments.branch.clone(),
    };

    let files = list::run(request, &arguments.room.sessions()).await?;

    match arguments.format {
        ListOutput::Text => print_file_columns(&files),
        ListOutput::Name => {
            for file in &files {
                println!("{}", file.path);
            }
        }
        ListOutput::Json => {
            let entries: Vec<serde_json::Value> = files
                .iter()
                .map(|file| {
                    serde_json::json!({
                        "path": file.path,
                        "size": file.size,
                        "object": file.object,
                    })
                })
                .collect();

            println!("{}", serde_json::json!({ "files": entries }));
        }
    }

    Ok(Outcome::Done)
}

/// `PATH  SIZE  STORED`: whether XGit keeps the file in the commit or as a content object.
fn print_file_columns(files: &[RoomFile]) {
    if files.is_empty() {
        return;
    }

    let header = vec!["PATH".to_owned(), "SIZE".to_owned(), "STORED".to_owned()];
    let mut rows = vec![header];
    for file in files {
        let stored = match file.object {
            Some(_) => "object",
            None => "commit",
        };

        rows.push(vec![
            file.path.clone(),
            size_text(file.size),
            stored.to_owned(),
        ]);
    }

    print_columns(&rows);
}

// xxx git upload

#[derive(Debug, Args)]
pub struct UploadArguments {
    #[command(flatten)]
    room: RoomArgs,

    /// Files or directories (with their contents) to upload
    #[arg(value_name = "FILE", required = true)]
    files: Vec<PathBuf>,

    /// Where in the repository they go; without it, the top
    #[arg(long, value_name = "DIR")]
    to: Option<String>,

    /// The commit's message; without it, "Upload <names>"
    #[arg(long, value_name = "TEXT")]
    message: Option<String>,

    /// The branch; a member without the write right uploads to personal/<account>
    #[arg(long, value_name = "NAME", default_value = "main")]
    branch: String,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_upload(arguments: &UploadArguments) -> CommandResult {
    let output = match arguments.output.format {
        Format::Text => OutputFormat::Text,
        Format::Json => OutputFormat::Json,
    };
    let request = upload::Arguments {
        room: arguments.room.options()?,
        files: arguments.files.clone(),
        to: arguments.to.clone(),
        message: arguments.message.clone(),
        branch: arguments.branch.clone(),
        output,
    };

    upload::run(request, &arguments.room.sessions()).await?;

    Ok(Outcome::Done)
}

// xxx git clone

#[derive(Debug, Args)]
pub struct CloneArguments {
    #[command(flatten)]
    room: RoomArgs,

    /// The new directory; without it, the room's name
    #[arg(value_name = "DIR")]
    directory: Option<PathBuf>,

    /// Leave large files as pointers; xxx git objects fetch brings their content later
    #[arg(long)]
    skip_content: bool,

    /// Clone an earlier epoch, to read it; without it, the current one
    #[arg(long, value_name = "N")]
    epoch: Option<u32>,
}

async fn run_clone(arguments: &CloneArguments) -> CommandResult {
    let request = clone::Arguments {
        room: arguments.room.options()?,
        directory: arguments.directory.clone(),
        skip_content: arguments.skip_content,
        epoch: arguments.epoch,
    };

    clone::run(request, &arguments.room.sessions()).await?;

    Ok(Outcome::Done)
}

// xxx git retain, xxx git objects fetch

#[derive(Debug, Args)]
pub struct RetainArguments {
    /// The xgit remote of the room
    #[arg(value_name = "REMOTE", default_value = "origin")]
    remote: String,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

async fn run_retain(arguments: &RetainArguments) -> CommandResult {
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    in_repository::run_retain(&arguments.remote, runtime_network, &sessions).await?;

    Ok(Outcome::Done)
}

#[derive(Debug, Args)]
pub struct ObjectsFetchArguments {
    /// Paths in the working tree
    #[arg(value_name = "PATH")]
    paths: Vec<String>,

    #[command(flatten)]
    secrets: VaultSecretArgs,
}

async fn run_objects_fetch(arguments: &ObjectsFetchArguments) -> CommandResult {
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    in_repository::run_objects_fetch(&arguments.paths, runtime_network, &sessions).await?;

    Ok(Outcome::Done)
}

#[derive(Debug, Args)]
pub struct RemoteHelperArguments {
    remote: String,
    address: String,
}
