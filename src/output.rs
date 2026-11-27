//! The `-o` of every command. Without it a command prints text for people; `-o json` prints
//! exactly one JSON object on standard output. Only the result goes to standard output:
//! progress, questions and the line `as …` go to standard error.
//!
//! A list will also take `-o name`. A format of one command only, such as `csv` of `sql query`,
//! is a named exception that command declares itself.

use clap::{Args, ValueEnum};
use serde::Serialize;

use crate::outcome::CommandError;

/// The format of a command that shows one result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Format {
    /// Text for people
    #[default]
    Text,
    /// One JSON object on standard output
    Json,
}

#[derive(Debug, Args)]
pub struct OutputArgs {
    /// The format of the result
    #[arg(
        short = 'o',
        value_name = "FORMAT",
        value_enum,
        default_value_t = Format::Text,
        help_heading = "Output"
    )]
    pub format: Format,
}

/// Prints `value` as one JSON object on standard output.
pub fn print_json(value: &impl Serialize) -> Result<(), CommandError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| anyhow::anyhow!("the result is no JSON: {error}"))?;
    println!("{text}");

    Ok(())
}
