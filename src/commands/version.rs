//! `xxx version [-o json]`: the version of xxx.

use clap::Args;
use serde::Serialize;

use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};

pub const EXAMPLES: &str = "Examples:
  xxx version
  xxx version -o json";

#[derive(Debug, Args)]
pub struct Arguments {
    #[command(flatten)]
    pub output: OutputArgs,
}

#[derive(Debug, Serialize)]
struct Version {
    program: &'static str,
    version: &'static str,
}

pub fn run(arguments: &Arguments) -> CommandResult {
    let version = Version {
        program: "xxx",
        version: env!("CARGO_PKG_VERSION"),
    };

    match arguments.output.format {
        Format::Json => print_json(&version)?,
        Format::Text => println!("{} {}", version.program, version.version),
    }

    Ok(Outcome::Done)
}
