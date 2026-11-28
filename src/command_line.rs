//! The tree of commands of xxx, the dispatch, and the end of a run: the exit code and how a
//! failure is shown. A command returns its outcome as a value ([`crate::outcome`]); this module
//! only turns it into the exit code and prints the error, as text on standard error or, with
//! `-o json`, as one object on standard output.

use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};

use crate::commands::{
    account, billing, board, card, company, completion, deployment, git, identity, meta,
    mirrorboard, release, sql, stack, update, vault, version, wallet,
};
use crate::outcome::{CommandError, CommandResult, EXIT_FAILED};
use crate::output::Format;

#[derive(Parser)]
#[command(
    name = "xxx",
    about = "The command line of Mirrorboards",
    disable_help_subcommand = true
)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Vaults: where your identities' keys are kept
    #[command(subcommand, disable_help_subcommand = true)]
    Vault(vault::Command),

    /// Identities: keys under a name, in a vault
    #[command(subcommand, disable_help_subcommand = true)]
    Identity(identity::Command),

    /// Mirrorboard instances: infra deploys them, owners sign their parts
    #[command(subcommand, disable_help_subcommand = true)]
    Mirrorboard(mirrorboard::Command),

    /// Deployments of mirrorboard instances: owners sign or refuse, infra withdraws
    #[command(subcommand, disable_help_subcommand = true)]
    Deployment(deployment::Command),

    /// Chain accounts of identities: make them, bind them, change their keys
    #[command(subcommand, disable_help_subcommand = true)]
    Account(account::Command),

    /// Company accounts, signed by their members with weights
    #[command(subcommand, disable_help_subcommand = true)]
    Company(company::Command),

    /// The content of cards of encrypted rooms
    #[command(subcommand, disable_help_subcommand = true)]
    Card(card::Command),

    /// Rooms' git repositories: list and upload files, clone them for plain git
    #[command(subcommand, disable_help_subcommand = true)]
    Git(git::Command),

    /// Rooms' SQLite databases: query them, change them, export or snapshot them
    #[command(subcommand, disable_help_subcommand = true)]
    Sql(sql::Command),

    /// Rooms' XMeta operations: run one, its parameters checked against the room's description
    #[command(subcommand, disable_help_subcommand = true)]
    Meta(meta::Command),

    /// Send one operation to an XBoard's HTTP server, found and typed by the server's own contract
    ///
    /// The words after the server follow the route tree of the server's contract, which it serves
    /// at /openapi.json: `topics start` is the operation topics/command/start of the router
    /// XBOARD. Words that stop at a group list its operations; --help after an operation shows its
    /// fields. A field is <NAME>=<VALUE>, typed by the operation's request; <NAME>=@<PATH> reads a
    /// local text file into a string field, and null gives null to a field that takes it. A
    /// request_key left out is a fresh random key, printed on standard error, so that the same
    /// request can be repeated. Everything is checked before anything is sent.
    ///
    /// Only the identity of --identity signs: the request carries a proof for the server's origin,
    /// as the identity's account (account:1.2.N) or, without an account on the network, as its
    /// key (key:MBT…). Without --identity the request goes unsigned, as a guest's.
    #[command(
        after_long_help = board::EXAMPLES,
        override_usage = board::USAGE,
        disable_help_flag = true
    )]
    Board(board::Arguments),

    /// Pulumi platforms and the passphrase slots of stacks: init, deploy, configure, destroy
    #[command(subcommand, disable_help_subcommand = true)]
    Stack(stack::Command),

    /// What XBilling charges your account: usage, a room, the dues of a day, records, settlements
    #[command(subcommand, disable_help_subcommand = true)]
    Billing(billing::Command),

    /// The methods of cli_wallet: reads of the chain, and writes signed by a vault's identity
    #[command(subcommand, disable_help_subcommand = true)]
    Wallet(wallet::Command),

    /// Releases of xxx: build, sign and publish one
    #[command(subcommand, disable_help_subcommand = true)]
    Release(release::Command),

    /// Update xxx to its newest release, or to the release TAG
    #[command(after_long_help = update::EXAMPLES)]
    Update(update::Arguments),

    /// Print the version of xxx
    #[command(after_long_help = version::EXAMPLES)]
    Version(version::Arguments),

    /// Print the script that completes xxx at a Tab in your shell
    #[command(after_long_help = completion::EXAMPLES)]
    Completion(completion::Arguments),
}

impl Command {
    /// The format a failure of the command is shown in: its `-o`.
    fn output_format(&self) -> Format {
        match self {
            Self::Vault(command) => command.output_format(),
            Self::Identity(command) => command.output_format(),
            Self::Mirrorboard(command) => command.output_format(),
            Self::Deployment(command) => command.output_format(),
            Self::Account(command) => command.output_format(),
            Self::Company(command) => command.output_format(),
            Self::Card(command) => command.output_format(),
            Self::Git(command) => command.output_format(),
            Self::Sql(command) => command.output_format(),
            Self::Meta(command) => command.output_format(),
            Self::Board(arguments) => arguments.output_format(),
            Self::Stack(command) => command.output_format(),
            Self::Billing(command) => command.output_format(),
            Self::Wallet(command) => command.output_format(),
            Self::Release(command) => command.output_format(),
            Self::Update(arguments) => arguments.output.format,
            Self::Version(arguments) => arguments.output.format,
            Self::Completion(_) => Format::Text,
        }
    }
}

/// The tree of every command and flag of xxx, as clap describes it.
pub fn command_tree() -> clap::Command {
    Arguments::command()
}

pub fn main() -> ExitCode {
    restore_default_sigpipe();

    // Pulumi starts the mirrorboard provider by its name; `mirrorboard deploy` makes that name a
    // link to this program, first in Pulumi's PATH. Nothing may be printed before the port.
    if started_as(mirrorboard_xxx_cli::tools::PROVIDER_PROGRAM) {
        return serve_mirrorboard_provider();
    }

    // Git starts the helper of xgit:// remotes by its name; `xxx git install` makes that name a
    // link to this program. Its standard output belongs to git.
    if started_as(git::HELPER_PROGRAM) {
        return git::serve_as_git_remote_helper();
    }

    // Sessions this program starts report it by this version (`status`).
    xkeys_xxx_cli::session::register_program_version(env!("CARGO_PKG_VERSION"));

    // A Tab in the shell runs xxx with COMPLETE set: it answers with candidates and exits here.
    clap_complete::CompleteEnv::with_factory(|| completion::with_values(command_tree())).complete();

    // A mistyped command ends here, with clap's message and the exit code 2.
    let arguments = Arguments::parse();

    let output_format = arguments.command.output_format();
    let result = run(&arguments.command);

    match result {
        Ok(outcome) => outcome.exit_code(),
        Err(error) => {
            show_error(&error, output_format);

            ExitCode::from(EXIT_FAILED)
        }
    }
}

/// Whether this program was started under the file name `name`.
fn started_as(name: &str) -> bool {
    let program = std::env::args_os().next();

    program
        .as_deref()
        .map(std::path::Path::new)
        .and_then(|path| path.file_name())
        .is_some_and(|file_name| file_name == name)
}

/// The mirrorboard provider, served to Pulumi's engine until it stops it.
fn serve_mirrorboard_provider() -> ExitCode {
    match mirrorboard_xxx_cli::tools::serve_provider() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}: {error:#}",
                mirrorboard_xxx_cli::tools::PROVIDER_PROGRAM
            );

            ExitCode::from(EXIT_FAILED)
        }
    }
}

/// Rust ignores SIGPIPE, so `xxx … | head` would panic on the closed pipe. With the default
/// action the process ends quietly when the reader goes away, like other Unix tools.
fn restore_default_sigpipe() {
    // SAFETY: restoring the default action of SIGPIPE at the start of the process, before any
    // other thread exists.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

fn run(command: &Command) -> CommandResult {
    match command {
        Command::Vault(command) => vault::run(command),
        Command::Identity(command) => identity::run(command),
        Command::Mirrorboard(command) => mirrorboard::run(command),
        Command::Deployment(command) => deployment::run(command),
        Command::Account(command) => account::run(command),
        Command::Company(command) => company::run(command),
        Command::Card(command) => card::run(command),
        Command::Git(command) => git::run(command),
        Command::Sql(command) => sql::run(command),
        Command::Meta(command) => meta::run(command),
        Command::Board(arguments) => board::run(arguments),
        Command::Stack(command) => stack::run(command),
        Command::Billing(command) => billing::run(command),
        Command::Wallet(command) => wallet::run(command),
        Command::Release(command) => release::run(command),
        Command::Update(arguments) => update::run(arguments),
        Command::Version(arguments) => version::run(arguments),
        Command::Completion(arguments) => completion::run(arguments),
    }
}

fn show_error(error: &CommandError, output_format: Format) {
    match output_format {
        Format::Json => println!("{}", error.to_json()),
        Format::Text => eprintln!("xxx: {}", error.message),
    }
}
