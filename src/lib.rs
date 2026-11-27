//! `xxx`: the new command line of Mirrorboards, which replaces `x` and `xx`
//! (`mirrorboards-cli/cli-spec`, `xxx.typ`). A command has the shape
//! `xxx <resource> <verb> [OBJECT]`, and every command uses one shared layer:
//!
//! - [`outcome`]: what a command comes to, its exit code and its error code.
//! - [`output`]: the `-o` formats; only the result goes to standard output.
//! - [`listing`]: the part of a long list shown, and `--watch`.
//! - [`identity`]: who acts, `--identity` and `--vault`, found in the vaults' catalogs.
//! - [`network`]: where, `--network` and `~/.config/mirrorboards/networks.toml`.
//! - [`terminal`]: questions, confirmations and the check for a terminal.
//! - [`secrets`]: the flag pairs that give a secret without a terminal.
//! - [`session`]: the vault session a command signs with.
//!
//! [`command_line`] holds the tree of commands and turns an outcome into the exit code;
//! `commands` has a module per resource. Domain logic comes from libraries (`xkeys-session`,
//! `xkeys-chain`), never from the `xx` modules of a tool.

pub mod command_line;
mod commands;
pub mod identity;
pub mod listing;
pub mod network;
pub mod outcome;
pub mod output;
pub mod release_signature;
pub mod secrets;
pub mod session;
pub mod terminal;

pub use command_line::{command_tree, main};
