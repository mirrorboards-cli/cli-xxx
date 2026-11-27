//! `xxx vault list`: the vaults of this computer, their guards, where they sync and their
//! identities, read without a password and without a server.

use clap::{Args, ValueEnum};
use serde::Serialize;
use xkeys_xxx_cli::listing::{VaultSummary, summaries};

use super::{guards_text, seconds_now, time_until, vaults};
use crate::outcome::{CommandResult, Outcome};
use crate::output::print_json;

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

fn sync_text(vault: &VaultSummary) -> String {
    let Some(sync) = &vault.sync else {
        return "this computer only".to_owned();
    };

    match sync.changes_waiting {
        true => format!("{} (changes waiting)", sync.place),
        false => sync.place.clone(),
    }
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

    let header = [
        "VAULT".to_owned(),
        "STATUS".to_owned(),
        "PORTABLE".to_owned(),
        "LOCAL".to_owned(),
        "SYNC".to_owned(),
        "IDENTITIES".to_owned(),
    ];
    let mut rows = vec![header];
    for vault in listed {
        let row = [
            vault.name.clone(),
            status_text(vault, now),
            guards_text(&vault.portable_guards),
            guards_text(&vault.local_guards),
            sync_text(vault),
            identities_text(vault),
        ];
        rows.push(row);
    }

    let columns = rows[0].len();
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();

    for row in &rows {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect();
        println!("{}", cells.join("  ").trim_end());
    }
}

fn print_framed(listed: &[VaultSummary], now: u64) {
    let mut table = comfy_table::Table::new();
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
            sync_text(vault),
            identities,
        ]);
    }

    println!("{table}");
}
