//! The flags every long list shares (cli-spec xxx.typ, "Zmiany we wszystkich grupach"): which part
//! it shows, `--tail <N>` (the default), `--head <N>` or `--all`, and `--watch`, which keeps
//! following the list every five seconds.

use clap::Args;

/// Which part of a list is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Newest(u64),
    Oldest(u64),
    Every,
    /// Neither flag: the list's own default.
    Default,
}

#[derive(Debug, Args)]
#[command(group(clap::ArgGroup::new("part").args(["tail", "head", "all"])))]
pub struct ListArgs {
    /// The N newest
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..), help_heading = "List")]
    pub tail: Option<u64>,

    /// The N oldest
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..), help_heading = "List")]
    pub head: Option<u64>,

    /// Every one, page after page
    #[arg(long, help_heading = "List")]
    pub all: bool,

    /// After the list, keep following it every five seconds and print each new or changed one;
    /// Ctrl-C ends it
    #[arg(long, help_heading = "List")]
    pub watch: bool,
}

impl ListArgs {
    pub fn part(&self) -> Part {
        if self.all {
            return Part::Every;
        }
        if let Some(count) = self.head {
            return Part::Oldest(count);
        }
        if let Some(count) = self.tail {
            return Part::Newest(count);
        }

        Part::Default
    }
}
