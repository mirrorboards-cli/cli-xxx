//! `xxx completion <SHELL>`: Tab completion. The shell asks xxx itself at every Tab
//! (`COMPLETE=<shell> xxx …`, clap_complete's dynamic completion), so besides commands and flags
//! it offers what is on this computer: the vaults for `--vault`, the identities' names for
//! `--identity`, and the networks for `--network`. The values are attached here, by the flags'
//! names, so no command needs to know about completion.

use std::ffi::OsStr;
use std::process::Command as Process;

use clap::{Arg, Args, Command, ValueEnum};
use clap_complete::engine::{ArgValueCompleter, CompletionCandidate};

use crate::identity::read_catalogs;
use crate::network::{network_names, networks_file};
use crate::outcome::{CommandResult, Outcome};

pub const EXAMPLES: &str = "Examples:
  xxx completion fish > ~/.config/fish/completions/xxx.fish
  source <(xxx completion zsh)";

#[derive(Debug, Args)]
pub struct Arguments {
    /// The shell to complete in
    shell: Shell,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Shell {
    Fish,
    Zsh,
    Bash,
}

impl Shell {
    fn name(self) -> &'static str {
        match self {
            Self::Fish => "fish",
            Self::Zsh => "zsh",
            Self::Bash => "bash",
        }
    }
}

/// Prints the script that makes the shell ask xxx at a Tab: xxx run again with `COMPLETE` set
/// prints it, as `clap_complete` writes it.
pub fn run(arguments: &Arguments) -> CommandResult {
    let program = std::env::current_exe()
        .map_err(|error| anyhow::anyhow!("cannot find this program: {error}"))?;

    let status = Process::new(program)
        .env("COMPLETE", arguments.shell.name())
        .status()
        .map_err(|error| anyhow::anyhow!("cannot run xxx for its completion script: {error}"))?;
    if !status.success() {
        return Err(anyhow::anyhow!("xxx did not print its completion script").into());
    }

    Ok(Outcome::Done)
}

/// `command` with the values of this computer attached to the flags that take them.
pub fn with_values(command: Command) -> Command {
    let command = command.mut_args(attach_to_arg);

    let subcommand_names: Vec<String> = command
        .get_subcommands()
        .map(|subcommand| subcommand.get_name().to_owned())
        .collect();

    let mut command = command;
    for name in subcommand_names {
        command = command.mut_subcommand(&name, with_values);
    }

    command
}

fn attach_to_arg(arg: Arg) -> Arg {
    let names_a_vault = arg
        .get_value_names()
        .is_some_and(|names| names.first().is_some_and(|name| name.as_str() == "VAULT"));
    if arg.is_positional() && names_a_vault {
        return arg.add(ArgValueCompleter::new(vaults));
    }

    match arg.get_long() {
        Some("vault") => arg.add(ArgValueCompleter::new(vaults)),
        Some("identity") => arg.add(ArgValueCompleter::new(identities)),
        Some("network") => arg.add(ArgValueCompleter::new(networks)),
        _ => arg,
    }
}

fn starting_with(typed: &OsStr, values: Vec<String>) -> Vec<CompletionCandidate> {
    let typed = typed.to_string_lossy();

    values
        .into_iter()
        .filter(|value| value.starts_with(typed.as_ref()))
        .map(CompletionCandidate::new)
        .collect()
}

/// The vaults of this computer; none when they cannot be read.
fn vaults(typed: &OsStr) -> Vec<CompletionCandidate> {
    let names = xkeys_session::vaults::default_directory()
        .and_then(|directory| xkeys_session::vaults::names_in(&directory))
        .unwrap_or_default();

    starting_with(typed, names)
}

/// The names of every identity the vaults' catalogs list, each once; a vault never opened here
/// has no catalog yet and offers none.
fn identities(typed: &OsStr) -> Vec<CompletionCandidate> {
    let Ok(directory) = xkeys_session::vaults::default_directory() else {
        return Vec::new();
    };
    let catalogs = read_catalogs(&directory).unwrap_or_default();

    let mut names: Vec<String> = catalogs
        .into_iter()
        .filter_map(|vault_catalog| vault_catalog.catalog)
        .flat_map(|catalog| catalog.identities)
        .map(|identity| identity.label)
        .collect();
    names.sort();
    names.dedup();

    starting_with(typed, names)
}

fn networks(typed: &OsStr) -> Vec<CompletionCandidate> {
    let Ok(file) = networks_file() else {
        return Vec::new();
    };

    starting_with(typed, network_names(&file))
}
