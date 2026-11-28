//! `xxx sql …`: rooms' SQLite databases. A query reads a room's database; exec sends statements
//! as one record; export writes the database, decrypted, to a plain SQLite file; snapshot gives
//! new members a starting point. The flows are `xsql_xxx_cli`; only a person acts, through the
//! vault session.

use std::path::PathBuf;

use anyhow::Context;
use clap::{Args, Subcommand, ValueEnum};
use xsql_xxx_cli::output::{ResultFormat, Rows, RowsFormat, print_rows, shown_cells};
use xsql_xxx_cli::room::RoomOptions;
use xsql_xxx_cli::{exec, export, query, snapshot};

use crate::identity::PersonArgs;
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::{Format, OutputArgs, framed_table};
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;

pub const QUERY_EXAMPLES: &str = "Examples:
  xxx sql query acta-network/dropzone 'select * from messages limit 5'
  xxx sql query 1.24.12 'select count(*) from cases' -o csv";

pub const EXEC_EXAMPLES: &str = "Examples:
  xxx sql exec acta-network/dropzone \"insert into notes(text) values ('hello')\"
  xxx sql exec acta-network/dropzone --file migration.sql";

pub const EXPORT_EXAMPLES: &str = "Examples:
  xxx sql export acta-network/dropzone dropzone.sqlite
  xxx sql export acta-network/dropzone dropzone.sqlite --watch";

pub const SNAPSHOT_EXAMPLES: &str = "Examples:
  xxx sql snapshot acta-network/dropzone";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Query a room's database; what the query changes stays here and is never sent
    #[command(after_long_help = QUERY_EXAMPLES)]
    Query(QueryArguments),

    /// Run statements on a room's database and send their changes as one record
    #[command(after_long_help = EXEC_EXAMPLES)]
    Exec(ExecArguments),

    /// Write a room's database, decrypted, to a plain SQLite file only you may read
    #[command(after_long_help = EXPORT_EXAMPLES)]
    Export(ExportArguments),

    /// Publish a snapshot of a room's database, which new members start from
    #[command(after_long_help = SNAPSHOT_EXAMPLES)]
    Snapshot(SnapshotArguments),
}

/// The room, its database and who acts, as every command takes them.
#[derive(Debug, Args)]
pub struct RoomArgs {
    /// The room: 1.24.N, or <OWNER>/<NAME> as the chain names it, e.g. acta-network/dropzone
    #[arg(value_name = "ROOM")]
    room: String,

    /// The database in the room
    #[arg(
        long,
        value_name = "NAME",
        default_value = "main",
        help_heading = "Room"
    )]
    database: String,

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
            database: self.database.clone(),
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
            Self::Query(arguments) => match arguments.format {
                QueryFormat::Json => Format::Json,
                QueryFormat::Text | QueryFormat::Csv => Format::Text,
            },
            Self::Exec(arguments) => arguments.output.format,
            Self::Export(arguments) => arguments.output.format,
            Self::Snapshot(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    // One thread: the database work runs on a blocking thread, and the chain's connection stays
    // on this runtime meanwhile.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Query(arguments) => runtime.block_on(run_query(arguments)),
        Command::Exec(arguments) => runtime.block_on(run_exec(arguments)),
        Command::Export(arguments) => runtime.block_on(run_export(arguments)),
        Command::Snapshot(arguments) => runtime.block_on(run_snapshot(arguments)),
    }
}

fn result_format(format: Format) -> ResultFormat {
    match format {
        Format::Text => ResultFormat::Text,
        Format::Json => ResultFormat::Json,
    }
}

// xxx sql query

/// The formats of `sql query`: text (a framed table), json and csv (a named exception).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum QueryFormat {
    /// A framed table
    #[default]
    Text,
    /// One JSON object with the rows
    Json,
    /// Comma-separated values, with a header line
    Csv,
}

#[derive(Debug, Args)]
pub struct QueryArguments {
    #[command(flatten)]
    room: RoomArgs,

    /// The query
    #[arg(value_name = "SQL")]
    sql: String,

    /// Read an earlier epoch of the room; without it, the current one
    #[arg(long, value_name = "N", help_heading = "Room")]
    epoch: Option<u32>,

    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = QueryFormat::Text,
        help_heading = "Output"
    )]
    format: QueryFormat,
}

async fn run_query(arguments: &QueryArguments) -> CommandResult {
    let request = query::Arguments {
        room: arguments.room.options()?,
        sql: arguments.sql.clone(),
        epoch: arguments.epoch,
    };

    let rows = query::run(request, &arguments.room.sessions()).await?;

    match arguments.format {
        QueryFormat::Text => print_framed_rows(&rows),
        QueryFormat::Json => print_rows(&rows, RowsFormat::Json)?,
        QueryFormat::Csv => print_rows(&rows, RowsFormat::Csv)?,
    }

    Ok(Outcome::Done)
}

/// The rows in a frame that fits the terminal, one line per row while they fit.
fn print_framed_rows(rows: &Rows) {
    let mut table = framed_table();
    table
        .load_preset(comfy_table::presets::UTF8_FULL_CONDENSED)
        .set_header(rows.columns.clone());

    for cells in shown_cells(rows) {
        table.add_row(cells);
    }

    println!("{table}");
}

// xxx sql exec

#[derive(Debug, Args)]
pub struct ExecArguments {
    #[command(flatten)]
    room: RoomArgs,

    /// The statements, run in order
    #[arg(
        value_name = "SQL",
        required_unless_present = "file",
        conflicts_with = "file"
    )]
    statements: Vec<String>,

    /// Read the statements from a .sql file, or from standard input with -
    #[arg(long, value_name = "FILE")]
    file: Option<PathBuf>,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_exec(arguments: &ExecArguments) -> CommandResult {
    let request = exec::Arguments {
        room: arguments.room.options()?,
        statements: arguments.statements.clone(),
        file: arguments.file.clone(),
        output: result_format(arguments.output.format),
    };

    exec::run(request, &arguments.room.sessions()).await?;

    Ok(Outcome::Done)
}

// xxx sql export

#[derive(Debug, Args)]
pub struct ExportArguments {
    #[command(flatten)]
    room: RoomArgs,

    /// The SQLite file to write
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Keep running and write the file again after every new record, until Ctrl+C
    #[arg(long)]
    watch: bool,

    /// Read an earlier epoch of the room; without it, the current one
    #[arg(long, value_name = "N", help_heading = "Room")]
    epoch: Option<u32>,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_export(arguments: &ExportArguments) -> CommandResult {
    let request = export::Arguments {
        room: arguments.room.options()?,
        file: arguments.file.clone(),
        watch: arguments.watch,
        epoch: arguments.epoch,
        output: result_format(arguments.output.format),
    };

    export::run(request, &arguments.room.sessions()).await?;

    Ok(Outcome::Done)
}

// xxx sql snapshot

#[derive(Debug, Args)]
pub struct SnapshotArguments {
    #[command(flatten)]
    room: RoomArgs,

    #[command(flatten)]
    output: OutputArgs,
}

async fn run_snapshot(arguments: &SnapshotArguments) -> CommandResult {
    let request = snapshot::Arguments {
        room: arguments.room.options()?,
        output: result_format(arguments.output.format),
    };

    snapshot::run(request, &arguments.room.sessions()).await?;

    Ok(Outcome::Done)
}
