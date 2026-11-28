//! `xxx vault list`: the vaults of this computer, their guards, where they sync and their
//! identities, read without a password and without a server.

use clap::{Args, ValueEnum};
use serde::Serialize;
use xkeys_xxx_cli::listing::{VaultSummary, summaries};

use super::{guards_text, seconds_now, time_until, vaults};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{framed_table, print_columns_cutting, print_json, terminal_width};

pub const LIST_EXAMPLES: &str = "Examples:
  xxx vault list
  xxx vault list -o table
  xxx vault list -o json";

/// The formats of `vault list`: those of every list, and `table`, framed with every identity on
/// a line of its own (a named exception the owner chose).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum ListFormat {
    /// One line per vault
    #[default]
    Text,
    /// One JSON object on standard output
    Json,
    /// The vaults' names, one per line
    Name,
    /// Framed, every identity on its own line with its accounts
    Table,
}

#[derive(Debug, Args)]
pub struct ListArguments {
    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = ListFormat::Text,
        help_heading = "Output"
    )]
    pub(super) format: ListFormat,
}

#[derive(Debug, Serialize)]
struct VaultList {
    vaults: Vec<VaultSummary>,
}

pub(super) async fn list(arguments: &ListArguments) -> CommandResult {
    let vaults = vaults()?;
    let listed = summaries(&vaults).await?;
    let now = seconds_now();

    match arguments.format {
        ListFormat::Json => print_json(&VaultList { vaults: listed })?,
        ListFormat::Name => {
            for vault in &listed {
                println!("{}", vault.name);
            }
        }
        ListFormat::Text => print_lines(&listed, now),
        ListFormat::Table => print_framed(&listed, now),
    }

    Ok(Outcome::Done)
}

fn status_text(vault: &VaultSummary, now: u64) -> String {
    match &vault.session {
        Some(session) => format!("unlocked, locks in {}", time_until(session.locks_at, now)),
        None => "locked".to_owned(),
    }
}

/// Where the vault syncs: on a terminal shortly, `file <NAME>.xkeys` or `server <HOST>`; whole
/// in a pipe.
fn sync_text(vault: &VaultSummary, short: bool) -> String {
    let Some(sync) = &vault.sync else {
        return "this computer only".to_owned();
    };

    let place = match short {
        true => short_place(&sync.place),
        false => sync.place.clone(),
    };

    match sync.changes_waiting {
        true => format!("{place} (changes waiting)"),
        false => place,
    }
}

/// `file:///…/acta-network.xkeys` as `file acta-network.xkeys`, `https://xkeys.example/` as
/// `server xkeys.example`.
fn short_place(place: &str) -> String {
    if let Some(path) = place.strip_prefix("file://") {
        let name = path.rsplit('/').next().unwrap_or(path);

        return format!("file {name}");
    }

    let without_scheme = place.split_once("://").map_or(place, |(_, rest)| rest);
    let host = without_scheme.split('/').next().unwrap_or(without_scheme);

    format!("server {host}")
}

fn identities_text(vault: &VaultSummary) -> String {
    let Some(identities) = &vault.identities else {
        return "unknown until opened".to_owned();
    };

    let names: Vec<&str> = identities
        .iter()
        .map(|identity| identity.name.as_str())
        .collect();

    match names.is_empty() {
        true => "-".to_owned(),
        false => names.join(", "),
    }
}

fn print_lines(listed: &[VaultSummary], now: u64) {
    if listed.is_empty() {
        eprintln!("there are no vaults on this computer");

        return;
    }

    let short = terminal_width().is_some();
    let header = ["VAULT", "STATUS", "PORTABLE", "LOCAL", "SYNC", "IDENTITIES"];
    let mut rows = vec![header.map(str::to_owned).to_vec()];
    for vault in listed {
        let row = vec![
            vault.name.clone(),
            status_text(vault, now),
            guards_text(&vault.portable_guards),
            guards_text(&vault.local_guards),
            sync_text(vault, short),
            identities_text(vault),
        ];
        rows.push(row);
    }

    // SYNC is cut first, then PORTABLE, STATUS and LOCAL, so that IDENTITIES keeps its start on
    // a narrow terminal (the owner, 2026-11-28).
    print_columns_cutting(&rows, &CUT_FOR_IDENTITIES);
}

/// The columns cut for IDENTITIES, in order: SYNC, PORTABLE, STATUS, LOCAL.
const CUT_FOR_IDENTITIES: [usize; 4] = [4, 2, 1, 3];

fn print_framed(listed: &[VaultSummary], now: u64) {
    let short = terminal_width().is_some();
    let mut table = framed_table();
    table.load_preset(comfy_table::presets::UTF8_FULL);
    table.set_header(["Vault", "Status", "Guards", "Sync", "Identities"]);

    for vault in listed {
        let guards = format!(
            "portable: {}\nlocal: {}",
            guards_text(&vault.portable_guards),
            guards_text(&vault.local_guards)
        );

        let identities = match &vault.identities {
            None => "unknown until opened".to_owned(),
            Some(identities) => identities
                .iter()
                .map(|identity| {
                    let accounts: Vec<String> = identity
                        .accounts
                        .iter()
                        .map(|account| format!("{} {}", account.account_id, account.name))
                        .collect();
                    let default = match identity.default {
                        true => " (default)",
                        false => "",
                    };

                    match accounts.is_empty() {
                        true => format!("{}{default}", identity.name),
                        false => format!("{}{default}: {}", identity.name, accounts.join(", ")),
                    }
                })
                .collect::<Vec<String>>()
                .join("\n"),
        };

        table.add_row([
            vault.name.clone(),
            status_text(vault, now),
            guards,
            sync_text(vault, short),
            identities,
        ]);
    }

    println!("{table}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_shown_shortly_as_its_file_or_its_server() {
        let file = "file:///Users/me/credentials/acta-network/acta-network.xkeys";

        assert_eq!(short_place(file), "file acta-network.xkeys");
        assert_eq!(
            short_place("https://xkeys.mirrorboards.network/"),
            "server xkeys.mirrorboards.network"
        );
    }
}
