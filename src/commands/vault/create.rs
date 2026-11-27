//! `xxx vault create <NAME>`: a new vault. Three questions, a flag each: where it lives
//! (`--sync-server` with `--sign-in`, or `--sync-file`), its portable guards (`--yubikey`,
//! `--no-recovery-code`) and its local guard (`--local-guard`, `--no-local-guard`). Without a
//! terminal nothing is asked: every secret and confirmation has its flag. `--wizard` asks the
//! questions one by one and shows the same command with its flags. The flows are
//! `xkeys_xxx_cli::create`, on the core that makes vaults for xx too.

use std::path::PathBuf;

use clap::{Args, ValueEnum};
use xkeys_xxx_cli::create::{
    Choices, CreateRequest, CreatedVault, NewLocalGuard, NewPlace, SignInChoice, create,
};

use super::{opening_error, vaults};
use crate::network::{NetworkArgs, find_network, networks_file};
use crate::outcome::{CommandError, CommandResult, ErrorCode, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::secrets::{LocalPasswordArgs, PinArgs, read_secret};
use crate::terminal::{self, YesArgs};

pub const CREATE_EXAMPLES: &str = "Examples:
  xxx vault create work
  xxx vault create work --sync-server --sign-in email --email me@example.com --yubikey
  xxx vault create ci --sync-file ./vaults --no-local-guard -o json --yes";

/// How another computer gets a vault on the xkeys server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum SignInWay {
    /// By plugging in the YubiKey, without an account
    Yubikey,
    /// By signing in with GitHub at XAuth, in a browser
    Github,
    /// By signing in with Google at XAuth, in a browser
    Google,
    /// By a code XAuth mails to --email
    Email,
}

/// The kind of local guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
enum LocalGuardKind {
    /// A password of this computer, asked twice
    #[default]
    Password,
    /// The plugged-in YubiKey, on this computer only, proven by the new recovery code
    Yubikey,
}

#[derive(Debug, Args)]
pub struct CreateArguments {
    /// The vault's name: 1 to 40 lowercase letters, digits and hyphens
    #[arg(value_name = "NAME", required_unless_present = "wizard")]
    name: Option<String>,

    /// Ask the questions one by one, and show the same command with its flags before creating
    #[arg(long)]
    wizard: bool,

    /// Keep the vault on the xkeys server of the network, so other computers get it; needs
    /// --sign-in
    #[arg(long, conflicts_with = "sync_file", help_heading = "Other computers")]
    sync_server: bool,

    /// Keep the vault in this file, <NAME>.xkeys, or a folder for it; another computer gets it
    /// with xxx vault import <FILE> --sync
    #[arg(long, value_name = "PATH", help_heading = "Other computers")]
    sync_file: Option<PathBuf>,

    /// With --sync-server: how another computer gets the vault
    #[arg(
        long,
        value_name = "HOW",
        value_enum,
        requires = "sync_server",
        help_heading = "Other computers"
    )]
    sign_in: Option<SignInWay>,

    /// With --sign-in email: the address XAuth mails its code to
    #[arg(long, value_name = "ADDRESS", help_heading = "Other computers")]
    email: Option<String>,

    #[command(flatten)]
    network: NetworkArgs,

    /// Also guard it with the plugged-in YubiKey, on any computer; implied by --sign-in yubikey
    #[arg(long, help_heading = "Guards")]
    yubikey: bool,

    /// Make no recovery code; only with a YubiKey: losing the key then loses the vault
    #[arg(long, help_heading = "Guards")]
    no_recovery_code: bool,

    /// Signing in alone opens the vault on another computer: the server keeps its recovery key;
    /// only with --sign-in github, google or email
    #[arg(long, help_heading = "Guards")]
    sign_in_recovery: bool,

    /// The kind of local guard: password or yubikey
    #[arg(
        long,
        value_name = "KIND",
        value_enum,
        default_value_t,
        conflicts_with = "no_local_guard",
        help_heading = "Guards"
    )]
    local_guard: LocalGuardKind,

    /// Set no local guard; open it here with its portable guards
    #[arg(long, help_heading = "Guards")]
    no_local_guard: bool,

    /// Also write a copy of the vault to DIR as <NAME>.xkeys; it opens with the recovery code or
    /// a YubiKey of the vault
    #[arg(long, value_name = "DIR", help_heading = "Backup")]
    backup: Option<PathBuf>,

    /// With --backup: also write the recovery code there; anyone with the folder can then open
    /// the vault
    #[arg(long, help_heading = "Backup")]
    backup_recovery_code: bool,

    #[command(flatten)]
    local_password: LocalPasswordArgs,

    #[command(flatten)]
    pin: PinArgs,

    /// The new recovery code is kept: written down, or kept by the script from -o json
    #[command(flatten)]
    yes: YesArgs,

    #[command(flatten)]
    pub(super) output: OutputArgs,
}

impl CreateArguments {
    /// The choices the flags make; `name` is the vault's.
    fn choices(&self, name: &str) -> Result<Choices, CommandError> {
        let place = match (self.sync_server, &self.sync_file) {
            (true, _) => self.server_place()?,
            (false, Some(path)) => NewPlace::InFile(path.clone()),
            (false, None) => NewPlace::Here,
        };

        if self.email.is_some() && self.sign_in != Some(SignInWay::Email) {
            return Err(anyhow::anyhow!("--email is the address of --sign-in email").into());
        }
        if self.sync_server && self.sign_in.is_none() {
            return Err(anyhow::anyhow!(
                "--sync-server needs --sign-in: how another computer gets {name} (yubikey, github, google or email)"
            )
            .into());
        }

        let local_guard = match (self.no_local_guard, self.local_guard) {
            (true, _) => NewLocalGuard::None,
            (false, LocalGuardKind::Password) => NewLocalGuard::Password,
            (false, LocalGuardKind::Yubikey) => NewLocalGuard::Yubikey,
        };

        Ok(Choices {
            place,
            yubikey: self.yubikey,
            local_guard,
            recovery_code: !self.no_recovery_code,
            backup: self.backup.clone(),
            backup_recovery_code: self.backup_recovery_code,
        })
    }

    fn server_place(&self) -> Result<NewPlace, CommandError> {
        let network_name = &self.network.network;
        let network = find_network(network_name, &networks_file()?)?;
        let xkeys = network.service_url(network_name, "xkeys")?.to_owned();
        let xauth = network.service_url(network_name, "xauth")?.to_owned();

        let sign_in = match self.sign_in {
            Some(SignInWay::Yubikey) | None => SignInChoice::Yubikey,
            Some(SignInWay::Github) => SignInChoice::Github,
            Some(SignInWay::Google) => SignInChoice::Google,
            Some(SignInWay::Email) => {
                let Some(address) = &self.email else {
                    return Err(anyhow::anyhow!("--sign-in email needs --email <ADDRESS>").into());
                };

                SignInChoice::Email(address.clone())
            }
        };

        Ok(NewPlace::OnServer {
            xkeys,
            xauth,
            sign_in,
            account_recovery: self.sign_in_recovery,
        })
    }
}

pub(super) async fn create_vault(arguments: &CreateArguments) -> CommandResult {
    if arguments.wizard {
        return wizard(arguments).await;
    }

    let Some(name) = &arguments.name else {
        return Err(anyhow::anyhow!("name the vault, or let --wizard ask for its name").into());
    };
    let choices = arguments.choices(name)?;

    make(arguments, name, &choices).await
}

/// Refuses what nobody could answer here, before anything is made, then makes the vault.
async fn make(arguments: &CreateArguments, name: &str, choices: &Choices) -> CommandResult {
    choices.check()?;

    let at_terminal = terminal::is_interactive();
    let json = arguments.output.format == Format::Json;
    let yes = arguments.yes.yes;

    if choices.signs_in_to_an_account() && !at_terminal {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "--sign-in github and google open a browser, and email waits for a mailed code, so they need a terminal",
        ));
    }
    if choices.recovery_code && !yes && (json || !at_terminal) {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "the recovery code is shown once, and someone must keep it: --yes says it is kept",
        ));
    }

    let wants_a_password = choices.local_guard == NewLocalGuard::Password;
    let password = match arguments.local_password.source() {
        Some(_) if !wants_a_password => {
            return Err(anyhow::anyhow!(
                "the vault gets no local password, so there is none to give with --local-password-stdin or --local-password-file"
            )
            .into());
        }
        Some(source) => Some(read_secret(&source, "the local password")?),
        None if wants_a_password && !at_terminal => {
            return Err(CommandError::new(
                ErrorCode::AnswerNeeded,
                "nobody can type the local password here: give it with --local-password-stdin or --local-password-file",
            ));
        }
        None => None,
    };
    let pin = match arguments.pin.source() {
        Some(source) => Some(read_secret(&source, "the PIN")?),
        None => None,
    };

    let keep_code = |code: &str| {
        if json {
            // The script keeps it from the output; --yes said so.
            return Ok(());
        }

        println!();
        println!("Recovery code, shown this once. Write it down and keep it off this computer:");
        println!();
        println!("    {code}");
        println!();

        let kept = terminal::confirm(
            "Is the code written down? It is not shown again.",
            &YesArgs { yes },
        )
        .map_err(|error| anyhow::anyhow!(error.message))?;
        if !kept {
            anyhow::bail!("nothing was saved; the command run again shows a new code");
        }

        Ok(())
    };

    let request = CreateRequest {
        name,
        choices,
        password,
        pin,
        at_terminal,
    };
    let vaults = vaults()?;
    let created = create(&vaults, request, keep_code)
        .await
        .map_err(opening_error)?;

    show(&created, arguments.output.format)
}

fn show(created: &CreatedVault, format: Format) -> CommandResult {
    if format == Format::Json {
        print_json(created)?;

        return Ok(Outcome::Done);
    }

    let vault = &created.vault;
    let line = match (&created.place, &created.account) {
        (None, _) => format!("{vault}: created, only on this computer"),
        (Some(place), Some(account)) => {
            format!(
                "{vault}: created and synced to {place}; another computer gets it by signing in as {account}"
            )
        }
        (Some(place), None) => format!("{vault}: created and synced to {place}"),
    };
    println!("{line}");

    if let Some(backup) = &created.backup {
        println!("backup: {}", backup.vault_file.display());
        if let Some(code_file) = &backup.recovery_code_file {
            println!(
                "backup: {} (with it, anyone opens the copy)",
                code_file.display()
            );
        }
    }
    for warning in &created.warnings {
        eprintln!("warning: {warning}");
    }

    Ok(Outcome::Done)
}

/// `--wizard`: the questions one by one at the terminal. The answers become the same choices the
/// flags make, and the command with those flags is shown before anything is made.
async fn wizard(arguments: &CreateArguments) -> CommandResult {
    if !terminal::is_interactive() {
        return Err(CommandError::new(
            ErrorCode::AnswerNeeded,
            "--wizard asks at a terminal; without one, give the flags",
        ));
    }

    let name = match &arguments.name {
        Some(name) => name.clone(),
        None => {
            let answer = terminal::ask_text("The vault's name:")?;
            answer.ok_or_else(|| {
                CommandError::new(ErrorCode::AnswerNeeded, "the vault needs a name")
            })?
        }
    };

    let places = [
        "only on this computer".to_owned(),
        "in a file (a git repository, a USB drive)".to_owned(),
        "on the xkeys server of the network".to_owned(),
    ];
    let place = terminal::choose(
        "Where does the vault live?",
        &places,
        "--sync-file or --sync-server",
    )?;

    let mut words = vec![
        "xxx".to_owned(),
        "vault".to_owned(),
        "create".to_owned(),
        name.clone(),
    ];
    let mut flags = CreateArguments {
        name: Some(name.clone()),
        wizard: false,
        sync_server: false,
        sync_file: None,
        sign_in: None,
        email: None,
        network: NetworkArgs {
            network: arguments.network.network.clone(),
        },
        yubikey: false,
        no_recovery_code: false,
        sign_in_recovery: false,
        local_guard: LocalGuardKind::Password,
        no_local_guard: false,
        backup: None,
        backup_recovery_code: false,
        local_password: LocalPasswordArgs {
            local_password_stdin: false,
            local_password_file: None,
        },
        pin: PinArgs {
            pin_stdin: false,
            pin_file: None,
        },
        yes: YesArgs { yes: false },
        output: OutputArgs {
            format: Format::Text,
        },
    };

    match place {
        1 => {
            let path = terminal::ask_text("The file, or a folder for <NAME>.xkeys:")?;
            let path = path.ok_or_else(|| {
                CommandError::new(ErrorCode::AnswerNeeded, "the file needs a path")
            })?;
            words.extend(["--sync-file".to_owned(), path.clone()]);
            flags.sync_file = Some(PathBuf::from(path));
        }
        2 => {
            flags.sync_server = true;
            words.push("--sync-server".to_owned());

            let ways = [
                "yubikey".to_owned(),
                "github".to_owned(),
                "google".to_owned(),
                "email".to_owned(),
            ];
            let way = terminal::choose("How does another computer get it?", &ways, "--sign-in")?;
            flags.sign_in = Some(
                [
                    SignInWay::Yubikey,
                    SignInWay::Github,
                    SignInWay::Google,
                    SignInWay::Email,
                ][way],
            );
            words.extend(["--sign-in".to_owned(), ways[way].clone()]);

            if flags.sign_in == Some(SignInWay::Email) {
                let address = terminal::ask_text("The address XAuth mails its code to:")?;
                let address = address.ok_or_else(|| {
                    CommandError::new(ErrorCode::AnswerNeeded, "email needs an address")
                })?;
                words.extend(["--email".to_owned(), address.clone()]);
                flags.email = Some(address);
            }
        }
        _ => {}
    }

    let signs_in_with_the_key = flags.sign_in == Some(SignInWay::Yubikey);
    if !signs_in_with_the_key {
        let with_key = terminal::confirm(
            "Also guard it with the plugged-in YubiKey, on any computer?",
            &YesArgs { yes: false },
        )?;
        if with_key {
            flags.yubikey = true;
            words.push("--yubikey".to_owned());
        }
    }

    let locals = [
        "a password of this computer".to_owned(),
        "the plugged-in YubiKey, on this computer only".to_owned(),
        "none".to_owned(),
    ];
    let local = terminal::choose(
        "The local guard:",
        &locals,
        "--local-guard or --no-local-guard",
    )?;
    match local {
        1 => {
            flags.local_guard = LocalGuardKind::Yubikey;
            words.extend(["--local-guard".to_owned(), "yubikey".to_owned()]);
        }
        2 => {
            flags.no_local_guard = true;
            words.push("--no-local-guard".to_owned());
        }
        _ => {}
    }

    let backup = terminal::ask_text("A folder for a backup copy (Enter: none):")?;
    if let Some(folder) = backup {
        words.extend(["--backup".to_owned(), folder.clone()]);
        flags.backup = Some(PathBuf::from(folder));
    }

    eprintln!("The same with flags: {}", words.join(" "));
    let go = terminal::confirm("Create the vault?", &YesArgs { yes: false })?;
    if !go {
        return Err(CommandError::new(ErrorCode::Failed, "nothing was created"));
    }

    let choices = flags.choices(&name)?;

    make(&flags, &name, &choices).await
}
