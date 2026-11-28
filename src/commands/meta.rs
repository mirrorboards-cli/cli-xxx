//! `xxx meta …`: the XMeta operations of rooms. `run` runs one operation from the description the
//! room keeps, with its parameters checked by name and type before anything is sent; only the
//! identity of `--identity` signs. The flow is `xmeta_xxx_cli`.

use anyhow::Context;
use clap::{Args, Subcommand};
use xgit_xxx_cli::options::RoomOptions;
use xmeta_xxx_cli::arguments::{OperationName, parse_arguments};
use xmeta_xxx_cli::person::{self, Done};
use xmeta_xxx_cli::run::Ran;
use xmeta_xxx_cli::xmeta_operations::xmeta_room::{Row, SqlValue};
use xmeta_xxx_cli::xmeta_operations::{FileOutcome, Principal, Wake, WakeOutcome, Wakes};

use crate::identity::{ActingIdentityArgs, find_acting_identity};
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, framed_table, print_json};
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;

pub const RUN_EXAMPLES: &str = "Examples:
  xxx meta run acta-network/bookshelf library.upload_pdf file=@Metacybernetyka.pdf title=Metacybernetyka author=\"Józef Kossecki\" language=pl --identity kacper-dela
  xxx meta run 1.24.12554 library.uploads_waiting --identity kacper-dela -o json";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run an operation of a room's XMeta kind, its parameters checked against the room first
    ///
    /// A parameter is <NAME>=<VALUE>; <NAME>=@<PATH> gives a local file to a file parameter,
    /// which goes to the room's repository before the row. A write that would change no row
    /// sends nothing, not even its file. A write announces its event only when it changed a row,
    /// and says whom the platform woke, queued or refused.
    #[command(after_long_help = RUN_EXAMPLES)]
    Run(RunArguments),
}

#[derive(Debug, Args)]
pub struct RunArguments {
    /// The room: 1.24.N, or <OWNER>/<NAME> as the chain names it, e.g. acta-network/bookshelf
    #[arg(value_name = "ROOM")]
    room: String,

    /// The operation, <KIND>.<OPERATION> as the room describes it, e.g. library.upload_pdf
    #[arg(value_name = "OPERATION")]
    operation: String,

    /// The parameters, <NAME>=<VALUE>; @<PATH> gives a local file to a file parameter
    #[arg(value_name = "NAME=VALUE")]
    parameters: Vec<String>,

    #[command(flatten)]
    identity: ActingIdentityArgs,

    /// Act for a company account the identity signs for alone
    #[arg(long = "as", value_name = "ACCOUNT", help_heading = "Identity")]
    acting_for: Option<String>,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Run(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    // One thread: the chain's connection stays on this runtime while the room is worked on.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Run(arguments) => runtime.block_on(run_operation(arguments)),
    }
}

async fn run_operation(arguments: &RunArguments) -> CommandResult {
    // The words are checked before any vault, chain or server is reached.
    let operation = OperationName::parse(&arguments.operation)?;
    let given = parse_arguments(&arguments.parameters)?;

    let network_name = &arguments.network.network;
    let network = find_network(network_name, &networks_file()?)?;
    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let found = find_acting_identity(&arguments.identity, &vaults_directory)?;

    let request = person::Arguments {
        room: RoomOptions {
            room: arguments.room.clone(),
            identity: Some(format!("{}/{}", found.vault, found.identity.label)),
            acting_for: arguments.acting_for.clone(),
            network_name: network_name.clone(),
            network: network.as_runtime_network(),
        },
        operation,
        arguments: given,
    };
    let sessions = CommandSessions {
        secrets: &arguments.secrets,
    };

    let done = person::run(request, &sessions).await?;

    match arguments.output.format {
        Format::Text => print_text(&done),
        Format::Json => print_json(&json_of(&done))?,
    }

    Ok(Outcome::Done)
}

/// A write: a line per file, the rows changed and the event; a read: its rows in a frame.
fn print_text(done: &Done) {
    let (executed, declared_event) = match &done.ran {
        Ran::Read { rows } => {
            print_framed_rows(rows);

            return;
        }
        Ran::Written {
            executed,
            declared_event,
        } => (executed, declared_event),
    };

    for file in &executed.files {
        let outcome = match file.outcome {
            FileOutcome::Committed => "committed to main",
            FileOutcome::AlreadyThere => "already in the room, not sent again",
            FileOutcome::NotSent => "not sent, the write changes no row",
        };
        println!("{}: {outcome}", file.path);
    }

    println!(
        "{} changed {} rows in {}",
        done.operation, executed.changed_rows, done.room
    );

    let event_line = match (&executed.announced, declared_event) {
        (Some(event), _) => format!("Announced {event}"),
        (None, Some(event)) => format!("No row changed, so {event} was not announced"),
        (None, None) => format!("{} announces no event", done.operation),
    };
    println!("{event_line}");

    if let Some(wakes) = &executed.wakes {
        for line in wake_lines(wakes) {
            println!("{line}");
        }
    }
}

/// A line per member the event reached. A refusal is no error of the command, the row is written
/// and waits for the member's next wake, so it is said as it is, with the reason.
fn wake_lines(wakes: &Wakes) -> Vec<String> {
    let Wakes::Reported(reported) = wakes else {
        return vec!["The platform did not say whom it woke".to_owned()];
    };
    if reported.is_empty() {
        return vec!["The event reached no member whose wake policy takes it".to_owned()];
    }

    reported.iter().map(wake_line).collect()
}

fn wake_line(wake: &Wake) -> String {
    let principal = principal_word(wake.principal);
    let outcome = match wake.outcome {
        WakeOutcome::Waking => "woken".to_owned(),
        WakeOutcome::Queued => "queued, wakes once more after its run".to_owned(),
        WakeOutcome::Delivered => "got the event in its awake cell".to_owned(),
        WakeOutcome::Refused => {
            let reason = wake.refusal.as_deref().unwrap_or("no reason given");
            format!("refused ({reason}), not woken now; the row waits for its next wake")
        }
    };

    format!("  {principal} {}: {outcome}", wake.name)
}

fn principal_word(principal: Principal) -> &'static str {
    match principal {
        Principal::Agent => "agent",
        Principal::XBot => "xbot",
        Principal::XAutomation => "xautomation",
    }
}

/// The platform's words of an outcome, as JSON gives them.
fn outcome_word(outcome: WakeOutcome) -> &'static str {
    match outcome {
        WakeOutcome::Waking => "waking",
        WakeOutcome::Queued => "queued",
        WakeOutcome::Delivered => "delivered",
        WakeOutcome::Refused => "refused",
    }
}

/// The wakes as JSON: a list in the platform's words, or null when nothing was announced or the
/// announcer did not learn them.
fn json_of_wakes(wakes: &Option<Wakes>) -> serde_json::Value {
    let Some(Wakes::Reported(reported)) = wakes else {
        return serde_json::Value::Null;
    };

    let entries: Vec<serde_json::Value> = reported
        .iter()
        .map(|wake| {
            serde_json::json!({
                "principal": principal_word(wake.principal),
                "name": wake.name,
                "outcome": outcome_word(wake.outcome),
                "refusal": wake.refusal,
            })
        })
        .collect();

    serde_json::Value::Array(entries)
}

/// The rows in a frame that fits the terminal; nothing for no rows.
fn print_framed_rows(rows: &[Row]) {
    let Some(first) = rows.first() else {
        eprintln!("No rows.");

        return;
    };

    let mut table = framed_table();
    table
        .load_preset(comfy_table::presets::UTF8_FULL_CONDENSED)
        .set_header(first.columns().to_vec());

    for row in rows {
        let cells: Vec<String> = row
            .columns()
            .iter()
            .map(|column| text_of(row.value(column).unwrap_or(&SqlValue::Null)))
            .collect();
        table.add_row(cells);
    }

    println!("{table}");
}

fn json_of(done: &Done) -> serde_json::Value {
    let rows = match &done.ran {
        Ran::Read { rows } => rows,
        Ran::Written { executed, .. } => {
            let files: Vec<serde_json::Value> = executed
                .files
                .iter()
                .map(|file| {
                    let outcome = match file.outcome {
                        FileOutcome::Committed => "committed",
                        FileOutcome::AlreadyThere => "already_there",
                        FileOutcome::NotSent => "not_sent",
                    };

                    serde_json::json!({
                        "parameter": file.parameter,
                        "path": file.path,
                        "outcome": outcome,
                    })
                })
                .collect();

            return serde_json::json!({
                "room": done.room,
                "operation": done.operation.to_string(),
                "files": files,
                "changed_rows": executed.changed_rows,
                "announced": executed.announced,
                "wakes": json_of_wakes(&executed.wakes),
            });
        }
    };

    let rows: Vec<serde_json::Value> = rows.iter().map(json_of_row).collect();

    serde_json::json!({
        "room": done.room,
        "operation": done.operation.to_string(),
        "rows": rows,
    })
}

/// A row as one object, its columns in the read's order.
fn json_of_row(row: &Row) -> serde_json::Value {
    let mut object = serde_json::Map::new();

    for column in row.columns() {
        let value = row.value(column).unwrap_or(&SqlValue::Null);
        let json_value = match value {
            SqlValue::Null => serde_json::Value::Null,
            SqlValue::Integer(integer) => serde_json::json!(integer),
            SqlValue::Real(real) => serde_json::json!(real),
            SqlValue::Text(text) => serde_json::json!(text),
            SqlValue::Blob(bytes) => serde_json::json!(hex::encode(bytes)),
        };

        object.insert(column.clone(), json_value);
    }

    serde_json::Value::Object(object)
}

/// A value as a cell shows it: NULL empty, bytes in hex.
fn text_of(value: &SqlValue) -> String {
    match value {
        SqlValue::Null => String::new(),
        SqlValue::Integer(integer) => integer.to_string(),
        SqlValue::Real(real) => real.to_string(),
        SqlValue::Text(text) => text.clone(),
        SqlValue::Blob(bytes) => hex::encode(bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused_xautomation() -> Wakes {
        Wakes::Reported(vec![
            Wake {
                principal: Principal::Agent,
                name: "librarian".to_owned(),
                outcome: WakeOutcome::Waking,
                refusal: None,
            },
            Wake {
                principal: Principal::XAutomation,
                name: "bookshelf-conversion".to_owned(),
                outcome: WakeOutcome::Refused,
                refusal: Some("source_limit".to_owned()),
            },
        ])
    }

    #[test]
    fn a_refused_wake_reads_as_refused_with_its_reason() {
        let lines = wake_lines(&refused_xautomation());

        assert_eq!(
            lines,
            [
                "  agent librarian: woken",
                "  xautomation bookshelf-conversion: refused (source_limit), not woken now; \
                 the row waits for its next wake",
            ]
        );
    }

    #[test]
    fn the_json_gives_each_wake_in_the_platforms_words() {
        let json = json_of_wakes(&Some(refused_xautomation()));

        assert_eq!(
            json[1],
            serde_json::json!({
                "principal": "xautomation",
                "name": "bookshelf-conversion",
                "outcome": "refused",
                "refusal": "source_limit",
            })
        );
        assert_eq!(
            json_of_wakes(&Some(Wakes::NotReported)),
            serde_json::Value::Null
        );
    }
}
