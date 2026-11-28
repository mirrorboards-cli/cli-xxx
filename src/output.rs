//! The `-o` of every command. Without it a command prints text for people; `-o json` prints
//! exactly one JSON object on standard output. Only the result goes to standard output:
//! progress, questions and the line `as …` go to standard error.
//!
//! A list will also take `-o name`. A format of one command only, such as `csv` of `sql query`,
//! is a named exception that command declares itself.
//!
//! Every list in text fits the terminal the same way (the owner, 2026-11-28): its lines are cut
//! with "…" at the terminal's width, and a framed table wraps inside its cells. A list that goes
//! to a pipe or a file keeps every line and value whole, and so does `-o json`.

use std::io::IsTerminal;

use clap::{Args, ValueEnum};
use comfy_table::{ContentArrangement, Table};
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

/// The width of the terminal standard output shows on; `None` when it goes to a pipe or a file,
/// where every line stays whole.
pub fn terminal_width() -> Option<usize> {
    let stdout = std::io::stdout();
    if !stdout.is_terminal() {
        return None;
    }

    let (terminal_size::Width(width), _) = terminal_size::terminal_size_of(&stdout)?;

    Some(usize::from(width))
}

/// `line` cut to `width` characters, the last of them "…"; whole without a width.
pub fn fit_line(line: &str, width: Option<usize>) -> String {
    let Some(width) = width else {
        return line.to_owned();
    };

    let fits = line.chars().count() <= width;
    if fits || width == 0 {
        return line.to_owned();
    }

    let kept: String = line.chars().take(width - 1).collect();

    format!("{kept}…")
}

/// Prints one line of a list: cut to the terminal's width, or whole in a pipe.
pub fn print_list_line(line: &str) {
    println!("{}", fit_line(line, terminal_width()));
}

/// Prints `rows`, the header first, as columns two spaces apart; on a terminal each line is cut
/// to its width, so the last column is cut first.
pub fn print_columns(rows: &[Vec<String>]) {
    let width = terminal_width();

    for line in column_lines(rows) {
        println!("{}", fit_line(&line, width));
    }
}

/// The lines of `rows` as columns two spaces apart, each column as wide as its widest cell.
fn column_lines(rows: &[Vec<String>]) -> Vec<String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| cell.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();

    rows.iter()
        .map(|row| {
            let cells: Vec<String> = row
                .iter()
                .zip(&widths)
                .map(|(cell, width)| format!("{cell:width$}"))
                .collect();

            cells.join("  ").trim_end().to_owned()
        })
        .collect()
}

/// A framed table that fits the terminal: its cells wrap inside the frame. In a pipe nothing
/// wraps. The caller loads the preset of its frame.
pub fn framed_table() -> Table {
    let mut table = Table::new();

    match terminal_width() {
        Some(width) => {
            let width = u16::try_from(width).unwrap_or(u16::MAX);
            table
                .set_content_arrangement(ContentArrangement::Dynamic)
                .set_width(width);
        }
        None => {
            table.set_content_arrangement(ContentArrangement::Disabled);
        }
    }

    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_wider_than_the_terminal_ends_in_an_ellipsis_at_its_width() {
        let line = "accounts-ai  locked  ai-registrar, ai-payer, ai-payee";

        let cut = fit_line(line, Some(30));

        assert_eq!(cut, "accounts-ai  locked  ai-regis…");
        assert_eq!(cut.chars().count(), 30);
        assert_eq!(fit_line(line, Some(80)), line);
        assert_eq!(fit_line(line, None), line);
    }

    #[test]
    fn columns_are_as_wide_as_their_widest_cell_and_the_last_has_no_padding() {
        let rows = vec![
            vec![
                "VAULT".to_owned(),
                "SYNC".to_owned(),
                "IDENTITIES".to_owned(),
            ],
            vec![
                "ci".to_owned(),
                "this computer only".to_owned(),
                "deployer".to_owned(),
            ],
        ];

        assert_eq!(
            column_lines(&rows),
            [
                "VAULT  SYNC                IDENTITIES",
                "ci     this computer only  deployer",
            ]
        );
    }
}
