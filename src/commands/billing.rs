//! `xxx billing …`: what XBilling charges a person's account: the usage of a period, one room,
//! the dues of a day, the usage records and the settlements. A person reads as its own account,
//! or with `--as` as a company account its identity signs for alone. The reads are
//! `xbilling_xxx_cli`; operators keep `x billing`.

use anyhow::Context;
use clap::{Args, Subcommand};
use cli_runtime::person_rooms::{RoomName, room_id_of};
use xbilling_xxx_cli::commands::{records, settlements};
use xbilling_xxx_cli::listing::{ListArguments, Selection, default_selection};
use xbilling_xxx_cli::period::PeriodArguments;
use xbilling_xxx_cli::reader::{ReadSettings, with_xbilling};
use xbilling_xxx_cli::time::{parse_day, parse_instant};
use xbilling_xxx_cli::{day_dues, room, usage};

use crate::identity::{ActingIdentityArgs, find_acting_identity};
use crate::listing::{ListArgs, Part};
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::{Format, OutputArgs};
use crate::secrets::VaultSecretArgs;
use crate::session::CommandSessions;

pub const USAGE_EXAMPLES: &str = "Examples:
  xxx billing usage show
  xxx billing usage show --since 2026-11-01 --as acta-network -o json";

pub const ROOM_EXAMPLES: &str = "Examples:
  xxx billing room show acta-network/dropzone
  xxx billing room show 1.24.12 --since 2026-11-20";

pub const DUES_EXAMPLES: &str = "Examples:
  xxx billing dues show
  xxx billing dues show --day 2026-11-26";

pub const RECORD_LIST_EXAMPLES: &str = "Examples:
  xxx billing record list
  xxx billing record list --room acta-network/dropzone --watch";

pub const SETTLEMENT_LIST_EXAMPLES: &str = "Examples:
  xxx billing settlement list
  xxx billing settlement list --day 2026-11-26 --all";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// What the account used in a period, by kind, priced by XBilling's daily dues
    #[command(subcommand, disable_help_subcommand = true)]
    Usage(UsageCommand),

    /// One room: its life and its bytes as XBilling sampled them, and what its members see
    #[command(subcommand, disable_help_subcommand = true)]
    Room(RoomCommand),

    /// The dues of a UTC day, line by line, priced by the trial rates
    #[command(subcommand, disable_help_subcommand = true)]
    Dues(DuesCommand),

    /// The usage records the account pays for
    #[command(subcommand, disable_help_subcommand = true)]
    Record(RecordCommand),

    /// What escrow took for the account's dues
    #[command(subcommand, disable_help_subcommand = true)]
    Settlement(SettlementCommand),
}

#[derive(Debug, Subcommand)]
pub enum UsageCommand {
    /// Show what the account used in a period
    #[command(after_long_help = USAGE_EXAMPLES)]
    Show(UsageArguments),
}

#[derive(Debug, Subcommand)]
pub enum RoomCommand {
    /// Show one room as XBilling charges it and as its members see it
    #[command(after_long_help = ROOM_EXAMPLES)]
    Show(RoomArguments),
}

#[derive(Debug, Subcommand)]
pub enum DuesCommand {
    /// Show the dues of one UTC day
    #[command(after_long_help = DUES_EXAMPLES)]
    Show(DuesArguments),
}

#[derive(Debug, Subcommand)]
pub enum RecordCommand {
    /// List the usage records the account pays for
    #[command(after_long_help = RECORD_LIST_EXAMPLES)]
    List(RecordListArguments),
}

#[derive(Debug, Subcommand)]
pub enum SettlementCommand {
    /// List what escrow took for the account's dues
    #[command(after_long_help = SETTLEMENT_LIST_EXAMPLES)]
    List(SettlementListArguments),
}

/// Who reads, on which network, in which format.
#[derive(Debug, Args)]
pub struct ReaderArgs {
    /// The identity that acts, by its name; xxx finds its vault on this computer
    ///
    /// Without it, the only identity here with an account on the network reads.
    #[arg(long, value_name = "IDENTITY", help_heading = "Identity")]
    identity: Option<String>,

    /// The vault, when more than one vault on this computer could be meant
    #[arg(long, value_name = "VAULT", help_heading = "Identity")]
    vault: Option<String>,

    /// Read as a company account the identity signs for alone
    #[arg(long = "as", value_name = "ACCOUNT", help_heading = "Identity")]
    acting_for: Option<String>,

    #[command(flatten)]
    network: NetworkArgs,

    #[command(flatten)]
    secrets: VaultSecretArgs,

    #[command(flatten)]
    output: OutputArgs,
}

impl ReaderArgs {
    fn settings(&self) -> Result<ReadSettings, CommandError> {
        let network_name = &self.network.network;
        let network = find_network(network_name, &networks_file()?)?;
        let json = self.output.format == Format::Json;
        let mut settings = ReadSettings::new(network_name, network.as_runtime_network(), json);

        settings.identity = self.identity_path()?;
        settings.acting_for = self.acting_for.clone();

        Ok(settings)
    }

    /// `<VAULT>/<IDENTITY>` of the identity named, found in the vaults' catalogs.
    fn identity_path(&self) -> Result<Option<String>, CommandError> {
        let Some(identity) = &self.identity else {
            if !self.secrets.given_sources().is_empty() {
                return Err(anyhow::anyhow!(
                    "a secret flag opens one vault: name the identity that reads with --identity"
                )
                .into());
            }

            return Ok(None);
        };

        let named = ActingIdentityArgs {
            identity: identity.clone(),
            vault: self.vault.clone(),
        };
        let vaults_directory = xkeys_session::vaults::default_directory()?;
        let found = find_acting_identity(&named, &vaults_directory)?;

        Ok(Some(format!("{}/{}", found.vault, found.identity.label)))
    }
}

impl Command {
    pub fn output_format(&self) -> Format {
        let reader = match self {
            Self::Usage(UsageCommand::Show(arguments)) => &arguments.reader,
            Self::Room(RoomCommand::Show(arguments)) => &arguments.reader,
            Self::Dues(DuesCommand::Show(arguments)) => &arguments.reader,
            Self::Record(RecordCommand::List(arguments)) => &arguments.reader,
            Self::Settlement(SettlementCommand::List(arguments)) => &arguments.reader,
        };

        reader.output.format
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Usage(UsageCommand::Show(arguments)) => runtime.block_on(show_usage(arguments)),
        Command::Room(RoomCommand::Show(arguments)) => runtime.block_on(show_room(arguments)),
        Command::Dues(DuesCommand::Show(arguments)) => runtime.block_on(show_dues(arguments)),
        Command::Record(RecordCommand::List(arguments)) => {
            runtime.block_on(list_records(arguments))
        }
        Command::Settlement(SettlementCommand::List(arguments)) => {
            runtime.block_on(list_settlements(arguments))
        }
    }
}

fn selection_of(list: &ListArgs) -> Selection {
    match list.part() {
        Part::Newest(count) => Selection::Newest(count),
        Part::Oldest(count) => Selection::Oldest(count),
        Part::Every => Selection::Every,
        Part::Default => default_selection(),
    }
}

// xxx billing usage show

#[derive(Debug, Args)]
pub struct UsageArguments {
    /// From this day or instant on: YYYY-MM-DD or RFC 3339, in UTC
    ///
    /// The first UTC day of the period [default: the first day of this month].
    #[arg(long, value_name = "DAY", value_parser = parse_day)]
    since: Option<jiff::civil::Date>,

    /// Before this day or instant: YYYY-MM-DD or RFC 3339, in UTC
    ///
    /// The day after the last one of the period [default: tomorrow].
    #[arg(long, value_name = "DAY", value_parser = parse_day)]
    until: Option<jiff::civil::Date>,

    #[command(flatten)]
    reader: ReaderArgs,
}

async fn show_usage(arguments: &UsageArguments) -> CommandResult {
    let settings = arguments.reader.settings()?;
    let sessions = CommandSessions {
        secrets: &arguments.reader.secrets,
    };
    let request = usage::Arguments {
        since: arguments.since,
        until: arguments.until,
    };

    usage::run(&settings, &sessions, request).await?;

    Ok(Outcome::Done)
}

// xxx billing room show

#[derive(Debug, Args)]
pub struct RoomArguments {
    /// The room: 1.24.N or <OWNER>/<NAME>
    #[arg(value_name = "ROOM")]
    room: String,

    /// From this day or instant on: YYYY-MM-DD or RFC 3339, in UTC
    ///
    /// The first UTC day of the period [default: today].
    #[arg(long, value_name = "DAY", value_parser = parse_day)]
    since: Option<jiff::civil::Date>,

    /// Before this day or instant: YYYY-MM-DD or RFC 3339, in UTC
    ///
    /// The day after the last one of the period [default: tomorrow].
    #[arg(long, value_name = "DAY", value_parser = parse_day)]
    until: Option<jiff::civil::Date>,

    #[command(flatten)]
    reader: ReaderArgs,
}

async fn show_room(arguments: &RoomArguments) -> CommandResult {
    let settings = arguments.reader.settings()?;
    let sessions = CommandSessions {
        secrets: &arguments.reader.secrets,
    };
    let request = room::Arguments {
        room: arguments.room.clone(),
        since: arguments.since,
        until: arguments.until,
    };

    room::run(&settings, &sessions, request).await?;

    Ok(Outcome::Done)
}

// xxx billing dues show

#[derive(Debug, Args)]
pub struct DuesArguments {
    /// The UTC day, YYYY-MM-DD or an RFC 3339 instant [default: today]
    #[arg(long, value_name = "DAY", value_parser = parse_day)]
    day: Option<jiff::civil::Date>,

    #[command(flatten)]
    reader: ReaderArgs,
}

async fn show_dues(arguments: &DuesArguments) -> CommandResult {
    let settings = arguments.reader.settings()?;
    let sessions = CommandSessions {
        secrets: &arguments.reader.secrets,
    };
    let request = day_dues::Arguments {
        day: arguments.day.map(|day| day.to_string()),
    };

    day_dues::run(&settings, &sessions, request).await?;

    Ok(Outcome::Done)
}

// xxx billing record list

#[derive(Debug, Args)]
pub struct RecordListArguments {
    #[command(flatten)]
    list: ListArgs,

    /// From this day or instant on: YYYY-MM-DD or RFC 3339, in UTC
    ///
    /// Records whose time starts then or later.
    #[arg(long, value_name = "WHEN", value_parser = parse_instant)]
    since: Option<i64>,

    /// Before this day or instant: YYYY-MM-DD or RFC 3339, in UTC
    ///
    /// Records whose time starts before it.
    #[arg(long, value_name = "WHEN", value_parser = parse_instant)]
    until: Option<i64>,

    /// Only records after this XBilling id, e.g. the last one already read
    #[arg(long, value_name = "ID", default_value_t = 0, value_parser = clap::value_parser!(i64).range(0..))]
    after: i64,

    /// Only records of this meter, e.g. cell_time
    #[arg(long, value_name = "METER")]
    meter: Option<String>,

    /// Only records of this principal, e.g. agent:claude-person-1-notes-agent
    #[arg(long, value_name = "PRINCIPAL")]
    principal: Option<String>,

    /// Only the records of this room, 1.24.N or <OWNER>/<NAME>: its life and its storage
    #[arg(long, value_name = "ROOM")]
    room: Option<String>,

    #[command(flatten)]
    reader: ReaderArgs,
}

async fn list_records(arguments: &RecordListArguments) -> CommandResult {
    let settings = arguments.reader.settings()?;
    let sessions = CommandSessions {
        secrets: &arguments.reader.secrets,
    };

    let mut request = records::Arguments {
        list: ListArguments {
            selection: selection_of(&arguments.list),
            watch: arguments.list.watch,
        },
        after: arguments.after,
        period: PeriodArguments {
            since: arguments.since,
            until: arguments.until,
        },
        meter: arguments.meter.clone(),
        principal: arguments.principal.clone(),
    };
    if let Some(room) = &arguments.room {
        let named = RoomName::parse(room)?;
        let room_id = room_id_of(&settings.network_name, &settings.network, &named).await?;
        request.only_principal(format!("room:{room_id}"))?;
    }

    let person = settings.person().await?;
    with_xbilling(&settings, &person, &sessions, async |client| {
        records::run(request, client, &settings.output, false).await
    })
    .await?;

    Ok(Outcome::Done)
}

// xxx billing settlement list

#[derive(Debug, Args)]
pub struct SettlementListArguments {
    /// The UTC day, YYYY-MM-DD or an RFC 3339 instant: the periods that overlap it
    #[arg(long, value_name = "DAY", value_parser = parse_day)]
    day: Option<jiff::civil::Date>,

    #[command(flatten)]
    list: ListArgs,

    #[command(flatten)]
    reader: ReaderArgs,
}

async fn list_settlements(arguments: &SettlementListArguments) -> CommandResult {
    let settings = arguments.reader.settings()?;
    let sessions = CommandSessions {
        secrets: &arguments.reader.secrets,
    };
    let request = settlements::Arguments {
        day: arguments.day.map(|day| day.to_string()),
        list: ListArguments {
            selection: selection_of(&arguments.list),
            watch: arguments.list.watch,
        },
    };

    let person = settings.person().await?;
    with_xbilling(&settings, &person, &sessions, async |client| {
        settlements::run(request, client, &settings.output).await
    })
    .await?;

    Ok(Outcome::Done)
}
