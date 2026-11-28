//! The rules of cli-spec xxx.typ, checked over the whole tree of commands: the names of flags,
//! their case, the formats of `-o`, the examples of every command and help without decision
//! ids. A new flag outside the lists below is a change of the lists, that is a decision of the
//! owner, written into the command map first.

use clap::{Arg, ArgAction, Command};

/// The flags every command may take (NX-20).
const SHARED_FLAGS: &[&str] = &[
    "identity",
    "vault",
    "as",
    "network",
    "yes",
    "preview",
    "wait",
    "no-wait",
    "watch",
    "local-password-stdin",
    "local-password-file",
    "pin-stdin",
    "pin-file",
    "recovery-code-stdin",
    "recovery-code-file",
    "slot-password-stdin",
    "slot-password-file",
    // The flags every long list and every period share (cli-spec xxx.typ, "Zmiany we wszystkich
    // grupach", accepted with the map).
    "tail",
    "head",
    "all",
    "since",
    "until",
];

/// Flags of one command, accepted with it in the command map: (command, flag).
const NAMED_FLAG_EXCEPTIONS: &[(&str, &str)] = &[
    ("xxx release publish", "draft"),
    ("xxx update", "check"),
    ("xxx vault unlock", "all"),
    ("xxx vault unlock", "for"),
    ("xxx vault unlock", "with"),
    ("xxx vault unlock", "foreground"),
    // Hidden: the session a background unlock starts is this program run again.
    ("xxx vault unlock", "serve-in-background"),
    // Hidden: the session of one command listens in that command's directory only.
    ("xxx vault unlock", "serve-for-command"),
    ("xxx vault lock", "all"),
    ("xxx vault import", "sync"),
    ("xxx vault import", "with"),
    ("xxx vault import", "local-guard"),
    ("xxx vault import", "unlock-for"),
    ("xxx vault guard remove", "key"),
    ("xxx vault update", "sync-file"),
    ("xxx deployment sign", "no-wait"),
    ("xxx deployment sign", "parallel"),
    ("xxx deployment sign", "settle-unknown"),
    ("xxx deployment refuse", "no-wait"),
    ("xxx deployment refuse", "parallel"),
    ("xxx deployment refuse", "settle-unknown"),
    ("xxx deployment withdraw", "approved"),
    ("xxx mirrorboard deploy", "stack"),
    ("xxx mirrorboard deploy", "xsystem"),
    ("xxx mirrorboard deploy", "github"),
    ("xxx mirrorboard deploy", "only-when-signed"),
    ("xxx deployment sign", "auto-sign-with-unlocked-identities"),
    (
        "xxx deployment refuse",
        "auto-sign-with-unlocked-identities",
    ),
    (
        "xxx mirrorboard deploy",
        "auto-sign-with-unlocked-identities",
    ),
    ("xxx stack configure", "change"),
    ("xxx stack configure", "values"),
    ("xxx stack destroy", "unprotect"),
    ("xxx mirrorboard ci create", "xsystem"),
    ("xxx mirrorboard ci create", "repo"),
    ("xxx mirrorboard ci create", "ci-vault"),
    ("xxx mirrorboard ci create", "ci-identity"),
    ("xxx mirrorboard ci create", "sync-file"),
    ("xxx mirrorboard ci create", "stack"),
    ("xxx account create", "registrar"),
    ("xxx account create", "xsystem"),
    ("xxx account create", "fund"),
    ("xxx account update", "owner-key"),
    ("xxx account update", "active-key"),
    ("xxx account update", "memo-key"),
    ("xxx company create", "xsystem"),
    ("xxx company create", "member"),
    ("xxx company create", "threshold"),
    ("xxx company update", "member"),
    ("xxx company update", "threshold"),
    ("xxx git list", "branch"),
    ("xxx git upload", "to"),
    ("xxx git upload", "message"),
    ("xxx git upload", "branch"),
    ("xxx git clone", "skip-content"),
    ("xxx git clone", "epoch"),
    ("xxx sql query", "database"),
    ("xxx sql query", "epoch"),
    ("xxx sql exec", "database"),
    ("xxx sql exec", "file"),
    ("xxx sql export", "database"),
    ("xxx sql export", "epoch"),
    // Follows the room's log and writes the file again, not a list.
    ("xxx sql export", "watch"),
    ("xxx sql snapshot", "database"),
    // Follows the node's subscription, block by block, not a list every five seconds.
    ("xxx wallet get_dynamic_global_properties", "watch"),
    // Follows the deployment's stream in XSystem until it ends, not a list every five seconds.
    ("xxx deployment sign", "watch"),
    ("xxx billing dues show", "day"),
    ("xxx billing settlement list", "day"),
    ("xxx billing record list", "after"),
    ("xxx billing record list", "meter"),
    ("xxx billing record list", "principal"),
    ("xxx billing record list", "room"),
    ("xxx vault create", "wizard"),
    ("xxx vault create", "sync-server"),
    ("xxx vault create", "sync-file"),
    ("xxx vault create", "sign-in"),
    ("xxx vault create", "email"),
    ("xxx vault create", "yubikey"),
    ("xxx vault create", "no-recovery-code"),
    ("xxx vault create", "sign-in-recovery"),
    ("xxx vault create", "local-guard"),
    ("xxx vault create", "no-local-guard"),
    ("xxx vault create", "backup"),
    ("xxx vault create", "backup-recovery-code"),
    // After a group or an operation, the help of what the server's contract has there; a flag of
    // its own, because clap's help knows only the commands of xxx.
    ("xxx board", "help"),
];

/// The formats of `-o` (NX-9); `name` only in a list.
const SHARED_FORMATS: &[&str] = &["text", "json"];
const LIST_FORMAT: &str = "name";

/// The commands of `xxx wallet` are cli_wallet's methods (NX-2): their flags carry the names of
/// the methods' arguments, and their result prints as `-o fields` by default (NX-9).
const WALLET: &str = "xxx wallet ";
const WALLET_FORMAT: &str = "fields";

/// Formats of one command, accepted with it in the command map: (command, format).
const NAMED_FORMAT_EXCEPTIONS: &[(&str, &str)] = &[
    ("xxx vault list", "table"),
    ("xxx mirrorboard deploy", "markdown"),
    ("xxx sql query", "csv"),
];

/// A command with its full name, e.g. `xxx release publish`.
struct Named<'a> {
    name: String,
    command: &'a Command,
}

fn every_command(command: &Command) -> Vec<Named<'_>> {
    let mut named = Vec::new();
    collect(command, command.get_name().to_owned(), &mut named);

    named
}

fn collect<'a>(command: &'a Command, name: String, named: &mut Vec<Named<'a>>) {
    for subcommand in command.get_subcommands() {
        let sub_name = format!("{name} {}", subcommand.get_name());
        collect(subcommand, sub_name, named);
    }

    named.push(Named { name, command });
}

fn is_leaf(command: &Command) -> bool {
    command.get_subcommands().next().is_none()
}

/// The flags a command declares. clap's own help (`-h`), which a command declares itself when it
/// has a `--help` of its own, is no flag of the lists.
fn flags(command: &Command) -> impl Iterator<Item = &Arg> {
    command.get_arguments().filter(|arg| {
        let is_clap_help = matches!(
            arg.get_action(),
            ArgAction::Help | ArgAction::HelpShort | ArgAction::HelpLong
        );

        !arg.is_positional() && !is_clap_help
    })
}

fn is_kebab_case(name: &str) -> bool {
    let parts_are_words = name.split('-').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    });

    !name.is_empty() && parts_are_words
}

/// Whether `text` names a decision, such as `NX-9` or `PX-12`: a word of one to four capitals, a
/// hyphen and digits that end the word. A signing code such as `7K2F-9QXM-AC5T` is no decision.
fn names_a_decision(text: &str) -> bool {
    let characters: Vec<char> = text.chars().collect();

    for (index, character) in characters.iter().enumerate() {
        if *character != '-' || index == 0 {
            continue;
        }

        let capitals_before = characters[..index]
            .iter()
            .rev()
            .take_while(|c| c.is_ascii_uppercase())
            .count();
        let word_starts_with_them = index == capitals_before
            || !characters[index - capitals_before - 1].is_ascii_alphanumeric();

        let digits_after = characters[index + 1..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let after_digits = characters.get(index + 1 + digits_after);
        let word_ends_with_them = after_digits.is_none_or(|c| !c.is_ascii_alphanumeric());

        let is_a_decision = (1..=4).contains(&capitals_before)
            && word_starts_with_them
            && digits_after > 0
            && word_ends_with_them;
        if is_a_decision {
            return true;
        }
    }

    false
}

/// Every text of a command's help: its descriptions and those of its arguments.
fn help_texts(command: &Command) -> Vec<String> {
    let own = [
        command.get_about(),
        command.get_long_about(),
        command.get_after_help(),
        command.get_after_long_help(),
    ];
    let of_arguments = command
        .get_arguments()
        .flat_map(|arg| [arg.get_help(), arg.get_long_help()]);

    own.into_iter()
        .chain(of_arguments)
        .flatten()
        .map(|text| text.to_string())
        .collect()
}

#[test]
fn every_flag_is_shared_or_a_named_exception() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        for arg in flags(command) {
            let is_output = arg.get_short() == Some('o') && arg.get_long().is_none();
            if is_output {
                continue;
            }

            let Some(long) = arg.get_long() else {
                refused.push(format!("{name}: -{:?} has no long name", arg.get_short()));
                continue;
            };
            if arg.get_short().is_some() {
                refused.push(format!(
                    "{name}: --{long} has a short name; only -o has one"
                ));
            }

            let shared = SHARED_FLAGS.contains(&long);
            let named_exception = NAMED_FLAG_EXCEPTIONS.contains(&(name.as_str(), long));
            let an_argument_of_cli_wallet = name.starts_with(WALLET);
            if !shared && !named_exception && !an_argument_of_cli_wallet {
                refused.push(format!("{name}: --{long} is on no list"));
            }
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn commands_and_flags_are_kebab_case() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        let under_wallet = name.starts_with("xxx wallet ");
        if under_wallet {
            continue;
        }

        if !is_kebab_case(command.get_name()) {
            refused.push(name.clone());
        }
        for long in flags(command).filter_map(Arg::get_long) {
            if !is_kebab_case(long) {
                refused.push(format!("{name} --{long}"));
            }
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn output_takes_only_the_shared_formats() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        let is_list = command.get_name() == "list";
        let output = flags(command).find(|arg| arg.get_short() == Some('o'));
        let Some(output) = output else {
            continue;
        };

        for value in output.get_possible_values() {
            let format = value.get_name();
            let shared = SHARED_FORMATS.contains(&format);
            let of_a_list = is_list && format == LIST_FORMAT;
            let named_exception = NAMED_FORMAT_EXCEPTIONS.contains(&(name.as_str(), format));
            let of_the_wallet = name.starts_with(WALLET) && format == WALLET_FORMAT;

            if !shared && !of_a_list && !named_exception && !of_the_wallet {
                refused.push(format!("{name}: -o {format}"));
            }
        }

        let default = output
            .get_default_values()
            .first()
            .map(|value| value.to_string_lossy().into_owned());
        let expected_default = match name.starts_with(WALLET) {
            true => WALLET_FORMAT,
            false => "text",
        };
        if default.as_deref() != Some(expected_default) {
            refused.push(format!(
                "{name}: -o is {default:?} by default, not {expected_default}"
            ));
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn every_command_has_one_to_three_examples_of_itself() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        if !is_leaf(command) {
            continue;
        }
        // A hidden command is started by another program (git's helper and filter), not by a
        // person, so its help shows no examples.
        if command.is_hide_set() {
            continue;
        }

        let examples = command
            .get_after_long_help()
            .map(|text| text.to_string())
            .unwrap_or_default();
        let Some(calls) = examples.strip_prefix("Examples:\n") else {
            refused.push(format!("{name}: no section Examples"));
            continue;
        };

        let calls: Vec<&str> = calls.lines().collect();
        if !(1..=3).contains(&calls.len()) {
            refused.push(format!("{name}: {} examples", calls.len()));
        }
        let prefix = format!("{name} ");
        for call in calls {
            let call = call.trim_start();
            let alone = call == name;
            let with_arguments = call.starts_with(&prefix);
            let inside_a_shell_line = call.contains(&format!("({prefix}"));
            let calls_itself = alone || with_arguments || inside_a_shell_line;
            if !calls_itself {
                refused.push(format!(
                    "{name}: the example `{call}` calls another command"
                ));
            }
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn every_command_has_a_description_of_one_line() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        let about = command.get_about().map(|text| text.to_string());

        match about {
            None => refused.push(format!("{name}: no description")),
            Some(about) if about.contains('\n') => refused.push(format!("{name}: {about:?}")),
            Some(_) => {}
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn help_names_no_decisions() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        for text in help_texts(command) {
            if names_a_decision(&text) {
                refused.push(format!("{name}: {text:?}"));
            }
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn a_shared_flag_reads_the_same_in_every_command() {
    let tree = cli_xxx::command_tree();
    let mut first_help: Vec<(String, String, String)> = Vec::new();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        for arg in flags(command) {
            let Some(long) = arg.get_long() else {
                continue;
            };
            let named_exception = NAMED_FLAG_EXCEPTIONS.contains(&(name.as_str(), long));
            if !SHARED_FLAGS.contains(&long) || named_exception {
                continue;
            }

            let help = arg
                .get_help()
                .map(|text| text.to_string())
                .unwrap_or_default();
            let earlier = first_help.iter().find(|(flag, _, _)| flag == long);
            match earlier {
                Some((_, earlier_help, earlier_command)) if *earlier_help != help => {
                    refused.push(format!("--{long}: {earlier_command} and {name} differ"));
                }
                Some(_) => {}
                None => first_help.push((long.to_owned(), help, name.clone())),
            }
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn there_is_no_version_flag_and_no_help_command() {
    let tree = cli_xxx::command_tree();
    let mut refused = Vec::new();

    for Named { name, command } in every_command(&tree) {
        if flags(command).any(|arg| arg.get_long() == Some("version")) {
            refused.push(format!("{name}: --version; `xxx version` is the one way"));
        }

        let help_subcommand_is_on = !command.is_disable_help_subcommand_set();
        if !is_leaf(command) && help_subcommand_is_on {
            refused.push(format!("{name}: a help command beside -h and --help"));
        }
    }

    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn a_decision_id_is_recognised_and_plain_words_are_not() {
    assert!(names_a_decision("as PX-9 says"));
    assert!(names_a_decision("(NX-15)"));
    assert!(!names_a_decision("kebab-case and no-wait"));
    assert!(!names_a_decision("e.g. v0.1.0, x-1"));
    assert!(!names_a_decision("xsystem.acta.network/7K2F-9QXM-AC5T"));
}
