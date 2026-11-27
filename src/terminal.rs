//! The one place where xxx asks the person something. Every question has a flag that answers
//! it, and every confirmation takes `--yes`. Without a terminal nothing is asked: a missing
//! answer is an error that names the flag.

use std::io::IsTerminal;

use clap::Args;
use dialoguer::{Confirm, Input, Select};

use crate::outcome::{CommandError, ErrorCode};

/// `--yes` of a command that asks for confirmation.
#[derive(Debug, Args)]
pub struct YesArgs {
    /// Answer yes to every confirmation of this command
    #[arg(long)]
    pub yes: bool,
}

/// Whether the person can be asked: standard input and standard error are a terminal. The
/// questions go to standard error, so standard output keeps only the result.
pub fn is_interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// Asks to confirm `question`, unless `--yes` answered it. Without a terminal the missing answer
/// is an error that names `--yes`.
pub fn confirm(question: &str, yes: &YesArgs) -> Result<bool, CommandError> {
    if yes.yes {
        return Ok(true);
    }

    if !is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            format!("{question} There is no terminal to ask at; --yes answers yes"),
        ));
    }

    let answer = Confirm::new()
        .with_prompt(question)
        .default(false)
        .interact()
        .map_err(|error| anyhow::anyhow!("cannot ask at the terminal: {error}"))?;

    Ok(answer)
}

/// Asks the person to type `word` to confirm `consequence`, unless `--yes` answered it: for a
/// change that loses something, a typed name is harder to give by mistake than a yes. Without a
/// terminal and without `--yes` it is an error that names `--yes`.
pub fn confirm_by_typing(consequence: &str, word: &str, yes: &YesArgs) -> Result<(), CommandError> {
    if yes.yes {
        return Ok(());
    }

    if !is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            format!("{consequence}. There is no terminal to ask at; --yes confirms it"),
        ));
    }

    eprintln!("{consequence}.");
    let typed: String = Input::new()
        .with_prompt(format!("Type {word} to confirm"))
        .allow_empty(true)
        .interact_text()
        .map_err(|error| anyhow::anyhow!("cannot ask at the terminal: {error}"))?;

    if typed.trim() != word {
        return Err(CommandError::new(
            ErrorCode::Failed,
            format!("nothing was changed: the word typed was not {word}"),
        ));
    }

    Ok(())
}

/// Asks for a line of text at the terminal; an empty answer is `None`. Only the wizard of
/// `vault create` asks so: every one of its answers is a flag too.
pub fn ask_text(question: &str) -> Result<Option<String>, CommandError> {
    if !is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            format!("{question} There is no terminal to ask at"),
        ));
    }

    let answer: String = Input::new()
        .with_prompt(question)
        .allow_empty(true)
        .interact_text()
        .map_err(|error| anyhow::anyhow!("cannot ask at the terminal: {error}"))?;
    let answer = answer.trim().to_owned();

    match answer.is_empty() {
        true => Ok(None),
        false => Ok(Some(answer)),
    }
}

/// Asks to choose one of `options` and gives the index of the one chosen. `flag` answers the
/// question without a terminal, e.g. `--vault <VAULT>`; without a terminal the error names it.
pub fn choose(question: &str, options: &[String], flag: &str) -> Result<usize, CommandError> {
    if !is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            format!("{question} There is no terminal to ask at; {flag} answers it"),
        ));
    }

    let chosen = Select::new()
        .with_prompt(question)
        .items(options)
        .default(0)
        .interact_opt()
        .map_err(|error| anyhow::anyhow!("cannot ask at the terminal: {error}"))?;

    chosen.ok_or_else(|| {
        CommandError::new(
            ErrorCode::AnswerNeeded,
            format!("nothing was chosen; {flag} answers it"),
        )
    })
}
