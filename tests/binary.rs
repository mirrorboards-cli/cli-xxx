//! The real program run as a person or CI runs it: its exit code, what goes to standard output
//! and to standard error, the shape of `-o json` and of an error in JSON, and the behaviour
//! without a terminal. Every run has a HOME of its own, so the vaults, sessions and networks of
//! this computer are never touched. Standard input is empty, so there is never a terminal.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A HOME of its own, in /tmp: a socket's path must stay short.
struct Home {
    directory: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("xxx")
            .tempdir_in("/tmp")
            .unwrap();

        Self { directory }
    }

    fn path(&self) -> &Path {
        self.directory.path()
    }

    /// A vault whose catalog lists `identities`, as xkeys writes it beside the vault's file.
    fn add_vault(&self, vault: &str, identities: &[&str]) {
        let folder = self.path().join(".config/xkeys/vaults").join(vault);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("vault"), b"sealed").unwrap();

        let mut catalog = String::new();
        for (index, label) in identities.iter().enumerate() {
            let entry = format!(
                "[[identities]]\nid = \"{index:02}\"\nlabel = \"{label}\"\nprofile = \"graphene\"\ndefault = false\n\n"
            );
            catalog.push_str(&entry);
        }
        std::fs::write(folder.join("identities.toml"), catalog).unwrap();
    }

    /// The socket a session of `vault` listens on.
    fn session_socket(&self, vault: &str) -> PathBuf {
        let sessions = self.path().join(".xkeys/sessions");
        std::fs::create_dir_all(&sessions).unwrap();

        sessions.join(format!("{vault}.sock"))
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.run_with(arguments, &[])
    }

    /// Runs xxx with `input` on its standard input.
    fn run_with_stdin(&self, arguments: &[&str], input: &str) -> Output {
        let mut program = Command::new(env!("CARGO_BIN_EXE_xxx"))
            .args(arguments)
            .env("HOME", self.path())
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_RUNTIME_DIR")
            .env_remove("COMPLETE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        let mut stdin = program.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);

        program.wait_with_output().unwrap()
    }

    fn run_with(&self, arguments: &[&str], environment: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xxx"));
        command
            .args(arguments)
            .env("HOME", self.path())
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_RUNTIME_DIR")
            .env_remove("COMPLETE")
            .stdin(Stdio::null());
        for (name, value) in environment {
            command.env(name, value);
        }

        command.output().unwrap()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// The error object of `-o json`: (code, message).
fn json_error(output: &Output) -> (String, String) {
    let object: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let code = object["error"]["code"].as_str().unwrap().to_owned();
    let message = object["error"]["message"].as_str().unwrap().to_owned();

    (code, message)
}

/// A session of an older program for `vault`: it answers `status` and refuses every other
/// request as one it does not know, as a session of xx does.
fn serve_an_older_session(socket: PathBuf) -> std::thread::JoinHandle<()> {
    let listener = UnixListener::bind(&socket).unwrap();

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let reader = BufReader::new(stream.try_clone().unwrap());

            for line in reader.lines() {
                let line = line.unwrap();
                let answer = match line.contains(r#""op":"status""#) {
                    true => {
                        r#"{"version":2,"vault":"releases","locks_at":0,"pid":1,"program_version":"0.5.1"}"#
                    }
                    false => r#"{"version":2,"error":"unknown variant `describe_identity`"}"#,
                };
                writeln!(stream, "{answer}").unwrap();
            }
        }
    })
}

#[test]
fn version_prints_only_the_result_on_stdout() {
    let home = Home::new();

    let text = home.run(&["version"]);
    let json = home.run(&["version", "-o", "json"]);

    assert_eq!(text.status.code(), Some(0));
    assert_eq!(
        stdout(&text),
        format!("xxx {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(stderr(&text), "");
    let object: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(
        object,
        serde_json::json!({
            "program": "xxx",
            "version": env!("CARGO_PKG_VERSION"),
        })
    );
}

#[test]
fn a_reader_that_goes_away_ends_the_program_quietly() {
    let home = Home::new();
    let mut program = Command::new(env!("CARGO_BIN_EXE_xxx"))
        .args(["version", "-o", "json"])
        .env("HOME", home.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // The reader closes the pipe before the program writes: as `xxx … | head -0`.
    drop(program.stdout.take());
    let output = program.wait_with_output().unwrap();

    assert!(!stderr(&output).contains("panicked"), "{}", stderr(&output));
}

#[test]
fn a_mistyped_command_exits_with_2_and_prints_nothing_on_stdout() {
    let home = Home::new();

    let mistyped = home.run(&["verison"]);
    let unknown_flag = home.run(&["version", "--version"]);

    assert_eq!(mistyped.status.code(), Some(2));
    assert_eq!(stdout(&mistyped), "");
    assert!(
        stderr(&mistyped).contains("'version'"),
        "{}",
        stderr(&mistyped)
    );
    assert_eq!(unknown_flag.status.code(), Some(2));
}

#[test]
fn an_unknown_identity_is_an_error_in_text_on_stderr_and_in_json_on_stdout() {
    let home = Home::new();
    home.add_vault("work", &["kacper"]);

    let text = home.run(&["release", "publish", "v0.1.0", "--identity", "releaser"]);
    let json = home.run(&[
        "release",
        "publish",
        "v0.1.0",
        "--identity",
        "releaser",
        "-o",
        "json",
    ]);

    assert_eq!(text.status.code(), Some(1));
    assert_eq!(stdout(&text), "");
    assert_eq!(
        stderr(&text),
        "xxx: no vault on this computer has the identity releaser\n"
    );
    assert_eq!(json.status.code(), Some(1));
    assert_eq!(json_error(&json).0, "identity_not_found");
    assert_eq!(stderr(&json), "");
}

#[test]
fn an_identity_in_two_vaults_without_a_terminal_names_the_vaults_and_the_flag() {
    let home = Home::new();
    home.add_vault("old", &["releaser"]);
    home.add_vault("releases", &["releaser"]);

    let output = home.run(&[
        "release",
        "publish",
        "v0.1.0",
        "--identity",
        "releaser",
        "-o",
        "json",
    ]);

    let (code, message) = json_error(&output);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(code, "vault_ambiguous");
    assert!(message.contains("old, releases"), "{message}");
    assert!(message.contains("--vault"), "{message}");
}

#[test]
fn a_locked_vault_stops_the_command_after_the_line_of_who_acts() {
    let home = Home::new();
    home.add_vault("old", &["releaser"]);
    home.add_vault("releases", &["releaser"]);

    let output = home.run(&[
        "release",
        "publish",
        "v0.1.0",
        "--identity",
        "releaser",
        "--vault",
        "releases",
        "-o",
        "json",
    ]);

    let (code, message) = json_error(&output);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(code, "vault_locked");
    assert!(message.contains("xx vault unlock releases"), "{message}");
    assert_eq!(stderr(&output), "as releaser (releases)\n");
}

#[test]
fn a_session_of_an_older_program_is_left_open_and_named() {
    let home = Home::new();
    home.add_vault("releases", &["releaser"]);
    let socket = home.session_socket("releases");
    let _session = serve_an_older_session(socket.clone());

    let output = home.run(&[
        "release",
        "publish",
        "v0.1.0",
        "--identity",
        "releaser",
        "-o",
        "json",
    ]);

    let (code, message) = json_error(&output);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(code, "session_outdated");
    assert!(message.contains("describe_identity"), "{message}");
    assert!(message.contains("0.5.1"), "{message}");
    assert!(socket.exists(), "the session's socket must stay");
}

#[test]
fn tab_completion_offers_the_identities_and_vaults_of_this_computer() {
    let home = Home::new();
    home.add_vault("releases", &["releaser"]);
    home.add_vault("work", &["kacper", "releaser"]);
    let complete = [("COMPLETE", "fish")];

    let identities = home.run_with(
        &[
            "--",
            "xxx",
            "release",
            "publish",
            "v0.1.0",
            "--identity",
            "",
        ],
        &complete,
    );
    let vaults = home.run_with(
        &["--", "xxx", "release", "publish", "v0.1.0", "--vault", "w"],
        &complete,
    );

    assert_eq!(stdout(&identities), "kacper\nreleaser\n");
    assert_eq!(stdout(&vaults), "work\n");
}

#[test]
fn completion_prints_a_script_that_asks_xxx() {
    let home = Home::new();

    let output = home.run(&["completion", "fish"]);

    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("COMPLETE=fish"),
        "{}",
        stdout(&output)
    );
}

/// A real vault `name` in `home`, opened by the local password written to a file only its owner
/// may read; gives back that file.
fn make_real_vault(home: &Home, name: &str, identities: &[&str]) -> PathBuf {
    make_real_vault_with_code(home, name, identities).0
}

/// [`make_real_vault`], giving back also a file with the vault's recovery code.
fn make_real_vault_with_code(home: &Home, name: &str, identities: &[&str]) -> (PathBuf, PathBuf) {
    let vaults_root = home.path().join(".config/xkeys/vaults");
    let recovery_code =
        xkeys_xxx_cli::testing::make_vault(&vaults_root, name, "a long local password", identities)
            .unwrap();

    let code_file = private_file(home, &format!("{name}.code"), &recovery_code);
    let password_file = private_file(home, &format!("{name}.password"), "a long local password");

    (password_file, code_file)
}

/// A file only its owner may read, holding `text` on its first line.
fn private_file(home: &Home, name: &str, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let file = home.path().join(name);
    std::fs::write(&file, format!("{text}\n")).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();

    file
}

fn json_of(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_vault_is_unlocked_listed_and_locked() {
    let home = Home::new();
    let password_file = make_real_vault(&home, "work", &["kacper"]);
    let password_file = password_file.to_str().unwrap();

    let unlocked = home.run(&[
        "vault",
        "unlock",
        "work",
        "--for",
        "2m",
        "--local-password-file",
        password_file,
    ]);
    let again = home.run(&["vault", "unlock", "work"]);
    let listed = home.run(&["vault", "list", "-o", "json"]);
    let names = home.run(&["vault", "list", "-o", "name"]);
    let locked = home.run(&["vault", "lock", "work", "-o", "json"]);
    let after = home.run(&["vault", "list", "-o", "json"]);

    assert_eq!(unlocked.status.code(), Some(0), "{}", stderr(&unlocked));
    assert_eq!(
        stdout(&unlocked),
        "work: unlocked for 2m; xxx vault lock work locks it now\n"
    );
    assert!(
        stdout(&again).starts_with("work: unlocked already"),
        "{}",
        stdout(&again)
    );

    let vault = &json_of(&listed)["vaults"][0];
    assert_eq!(vault["name"], "work");
    assert!(vault["session"]["locks_at"].is_u64(), "{vault}");
    assert_eq!(vault["local_guards"], serde_json::json!(["local-password"]));
    assert_eq!(
        vault["portable_guards"],
        serde_json::json!(["recovery-code"])
    );
    assert_eq!(vault["identities"][0]["name"], "kacper");
    assert_eq!(stdout(&names), "work\n");

    assert_eq!(
        json_of(&locked),
        serde_json::json!({
            "vaults": [{ "vault": "work", "was_unlocked": true }],
        })
    );
    assert!(json_of(&after)["vaults"][0]["session"].is_null());
}

#[test]
fn a_vault_without_a_terminal_and_without_a_secret_names_the_flags_and_stays_locked() {
    let home = Home::new();
    make_real_vault(&home, "work", &[]);

    let output = home.run(&["vault", "unlock", "work", "--with", "local"]);
    let listed = home.run(&["vault", "list", "-o", "json"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("--local-password-stdin"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("work stayed locked"),
        "{}",
        stderr(&output)
    );
    assert!(json_of(&listed)["vaults"][0]["session"].is_null());
}

#[test]
fn a_wrong_password_leaves_the_vault_locked() {
    let home = Home::new();
    let password_file = make_real_vault(&home, "work", &[]);
    std::fs::write(&password_file, "another password\n").unwrap();

    let output = home.run(&[
        "vault",
        "unlock",
        "work",
        "--local-password-file",
        password_file.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("does not open work"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_identity_is_made_in_a_locked_vault_opened_for_the_change_only() {
    let home = Home::new();
    let password_file = make_real_vault(&home, "work", &["kacper"]);

    let made = home.run(&[
        "identity",
        "create",
        "deployer",
        "--local-password-file",
        password_file.to_str().unwrap(),
        "-o",
        "json",
    ]);
    let listed = home.run(&["identity", "list", "-o", "json"]);
    let vaults = home.run(&["vault", "list", "-o", "json"]);

    assert_eq!(made.status.code(), Some(0), "{}", stderr(&made));
    let made = json_of(&made);
    assert_eq!(made["vault"], "work");
    assert_eq!(made["identity"], "deployer");
    assert_eq!(made["made_by"], "this_command");

    let listed = json_of(&listed);
    let names: Vec<&str> = listed["identities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|identity| identity["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"kacper") && names.contains(&"deployer"),
        "{names:?}"
    );
    assert!(
        json_of(&vaults)["vaults"][0]["session"].is_null(),
        "no session is left"
    );
}

#[test]
fn an_unlocked_vault_s_session_makes_the_identity() {
    let home = Home::new();
    let password_file = make_real_vault(&home, "work", &[]);
    let unlocked = home.run(&[
        "vault",
        "unlock",
        "work",
        "--for",
        "2m",
        "--local-password-file",
        password_file.to_str().unwrap(),
    ]);
    assert_eq!(unlocked.status.code(), Some(0), "{}", stderr(&unlocked));

    let made = home.run(&["identity", "create", "deployer", "-o", "json"]);
    let names = home.run(&["identity", "list", "-o", "name"]);
    home.run(&["vault", "lock", "work"]);

    assert_eq!(made.status.code(), Some(0), "{}", stderr(&made));
    assert_eq!(json_of(&made)["made_by"], "session");
    assert_eq!(stdout(&names), "deployer\n");
}

#[test]
fn a_new_identity_in_one_of_two_vaults_without_a_terminal_needs_the_vault_flag() {
    let home = Home::new();
    make_real_vault(&home, "home", &[]);
    make_real_vault(&home, "work", &[]);

    let output = home.run(&["identity", "create", "deployer", "-o", "json"]);

    let (code, message) = json_error(&output);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(code, "vault_ambiguous");
    assert!(
        message.contains("home, work") && message.contains("--vault"),
        "{message}"
    );
}

/// A vault made in another HOME and put in the file it syncs in, as CI gets it; gives back the
/// file and the vault's recovery code.
fn vault_in_a_file(name: &str) -> (Home, PathBuf, String) {
    let elsewhere = Home::new();
    let vaults_root = elsewhere.path().join(".config/xkeys/vaults");
    let recovery_code = xkeys_xxx_cli::testing::make_vault(
        &vaults_root,
        name,
        "a long local password",
        &["deployer"],
    )
    .unwrap();
    let file = xkeys_xxx_cli::testing::put_vault_in_file(
        &vaults_root,
        name,
        "a long local password",
        &elsewhere.path().join("shared"),
    )
    .unwrap();

    (elsewhere, file, recovery_code)
}

#[test]
fn ci_imports_the_vault_of_its_file_and_keeps_it_unlocked() {
    let (_elsewhere, file, recovery_code) = vault_in_a_file("ci");
    let home = Home::new();

    let imported = home.run_with_stdin(
        &[
            "vault",
            "import",
            file.to_str().unwrap(),
            "--sync",
            "--recovery-code-stdin",
            "--unlock-for",
            "2m",
            "-o",
            "json",
        ],
        &format!("{recovery_code}\n"),
    );
    let listed = home.run(&["vault", "list", "-o", "json"]);
    let identities = home.run(&["identity", "list", "-o", "name"]);
    home.run(&["vault", "lock", "ci"]);

    assert_eq!(imported.status.code(), Some(0), "{}", stderr(&imported));
    let imported = json_of(&imported);
    assert_eq!(imported["vault"], "ci");
    assert_eq!(imported["synced"], true);
    assert_eq!(
        imported["portable_guards"],
        serde_json::json!(["recovery-code"])
    );
    assert_eq!(imported["local_guards"], serde_json::json!([]));

    let vault = &json_of(&listed)["vaults"][0];
    assert!(vault["session"]["locks_at"].is_u64(), "{vault}");
    let place = vault["sync"]["place"].as_str().unwrap();
    assert!(
        place.starts_with("file://") && place.ends_with("ci.xkeys"),
        "{place}"
    );
    assert_eq!(stdout(&identities), "deployer\n");

    let kept_codes = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("xxx-vault-import-")
        })
        .count();
    assert_eq!(kept_codes, 0, "the kept recovery code is removed");
}

#[test]
fn a_backup_is_imported_with_a_local_password_and_a_taken_name_is_refused() {
    let (_elsewhere, file, recovery_code) = vault_in_a_file("work");
    let home = Home::new();

    let code_file = home.path().join("code");
    std::fs::write(&code_file, format!("{recovery_code}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&code_file, std::fs::Permissions::from_mode(0o600)).unwrap();

    let imported = home.run_with_stdin(
        &[
            "vault",
            "import",
            file.to_str().unwrap(),
            "--recovery-code-file",
            code_file.to_str().unwrap(),
            "--local-guard",
            "password",
            "--local-password-stdin",
        ],
        "a new local password\n",
    );
    let again = home.run(&[
        "vault",
        "import",
        file.to_str().unwrap(),
        "--recovery-code-file",
        code_file.to_str().unwrap(),
        "-o",
        "json",
    ]);

    assert_eq!(imported.status.code(), Some(0), "{}", stderr(&imported));
    assert!(
        stdout(&imported).contains("local guards: local-password"),
        "{}",
        stdout(&imported)
    );
    assert!(
        stdout(&imported).contains("only on this computer"),
        "{}",
        stdout(&imported)
    );
    assert_eq!(again.status.code(), Some(1));
    assert!(
        json_error(&again).1.contains("there is a vault work"),
        "{:?}",
        json_error(&again)
    );
}

#[test]
fn the_guards_of_a_vault_are_listed_and_a_local_password_is_replaced() {
    let home = Home::new();
    let (password_file, code_file) = make_real_vault_with_code(&home, "work", &[]);
    let code_file = code_file.to_str().unwrap();

    let listed = home.run(&["vault", "guard", "list", "work", "-o", "json"]);
    let second_password = home.run_with_stdin(
        &[
            "vault",
            "guard",
            "add",
            "work",
            "local-password",
            "--recovery-code-file",
            code_file,
            "--local-password-stdin",
        ],
        "another password\n",
    );
    let removed = home.run(&[
        "vault",
        "guard",
        "remove",
        "work",
        "local-password",
        "--recovery-code-file",
        code_file,
        "-o",
        "json",
    ]);
    let old_password_unlocks = home.run(&[
        "vault",
        "unlock",
        "work",
        "--local-password-file",
        password_file.to_str().unwrap(),
    ]);
    let added = home.run_with_stdin(
        &[
            "vault",
            "guard",
            "add",
            "work",
            "local-password",
            "--recovery-code-file",
            code_file,
            "--local-password-stdin",
        ],
        "a new local password\n",
    );
    let new_password_file = private_file(&home, "new.password", "a new local password");
    let new_password_unlocks = home.run(&[
        "vault",
        "unlock",
        "work",
        "--for",
        "1m",
        "--local-password-file",
        new_password_file.to_str().unwrap(),
    ]);
    home.run(&["vault", "lock", "work"]);

    let guards: Vec<String> = json_of(&listed)["guards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|guard| {
            format!(
                "{} {}",
                guard["scope"].as_str().unwrap(),
                guard["kind"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(guards, ["portable recovery-code", "local local-password"]);

    assert_eq!(second_password.status.code(), Some(1));
    assert!(
        stderr(&second_password).contains("has a local password already"),
        "{}",
        stderr(&second_password)
    );

    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    assert_eq!(json_of(&removed)["guard"], "local-password");
    assert_eq!(old_password_unlocks.status.code(), Some(1));
    assert!(
        stderr(&old_password_unlocks).contains("does not open with local"),
        "{}",
        stderr(&old_password_unlocks)
    );

    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    assert_eq!(
        new_password_unlocks.status.code(),
        Some(0),
        "{}",
        stderr(&new_password_unlocks)
    );
}

#[test]
fn a_change_of_guards_is_never_proven_by_the_local_password() {
    let home = Home::new();
    make_real_vault_with_code(&home, "work", &[]);

    let output = home.run(&[
        "vault",
        "guard",
        "remove",
        "work",
        "local-password",
        "-o",
        "json",
    ]);

    let (code, message) = json_error(&output);
    assert_eq!(code, "answer_needed");
    assert!(message.contains("--recovery-code-stdin"), "{message}");
}

#[test]
fn the_last_portable_guard_and_an_unkept_code_are_refused() {
    let home = Home::new();
    let (_, code_file) = make_real_vault_with_code(&home, "work", &[]);
    let code_file = code_file.to_str().unwrap();

    let last = home.run(&[
        "vault",
        "guard",
        "remove",
        "work",
        "recovery-code",
        "--recovery-code-file",
        code_file,
        "-o",
        "json",
    ]);
    let unkept = home.run(&[
        "vault",
        "guard",
        "add",
        "work",
        "recovery-code",
        "--recovery-code-file",
        code_file,
        "-o",
        "json",
    ]);

    assert!(
        json_error(&last).1.contains("last portable guard"),
        "{:?}",
        json_error(&last)
    );
    assert_eq!(json_error(&unkept).0, "answer_needed");
    assert!(
        json_error(&unkept).1.contains("--yes"),
        "{:?}",
        json_error(&unkept)
    );
}

#[test]
fn an_unlocked_vault_is_locked_for_a_change_of_its_guards_and_stays_locked() {
    let home = Home::new();
    let (password_file, code_file) = make_real_vault_with_code(&home, "work", &[]);
    home.run(&[
        "vault",
        "unlock",
        "work",
        "--for",
        "2m",
        "--local-password-file",
        password_file.to_str().unwrap(),
    ]);

    let removed = home.run(&[
        "vault",
        "guard",
        "remove",
        "work",
        "local-password",
        "--recovery-code-file",
        code_file.to_str().unwrap(),
        "-o",
        "json",
    ]);
    let listed = home.run(&["vault", "list", "-o", "json"]);

    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    assert_eq!(json_of(&removed)["locked_for_the_change"], true);
    assert!(json_of(&listed)["vaults"][0]["session"].is_null());
}

#[test]
fn a_vault_is_made_to_sync_in_a_file_and_synchronized_locked_and_unlocked() {
    let home = Home::new();
    let password_file = make_real_vault(&home, "work", &["kacper"]);
    let password_file = password_file.to_str().unwrap();
    let folder = home.path().join("shared");
    let folder_text = folder.to_str().unwrap();

    let local_only = home.run(&[
        "vault",
        "sync",
        "work",
        "--local-password-file",
        password_file,
        "-o",
        "json",
    ]);
    let updated = home.run(&[
        "vault",
        "update",
        "work",
        "--sync-file",
        folder_text,
        "--local-password-file",
        password_file,
        "-o",
        "json",
    ]);
    let again = home.run(&[
        "vault",
        "update",
        "work",
        "--sync-file",
        folder_text,
        "--local-password-file",
        password_file,
        "-o",
        "json",
    ]);
    let synced_locked = home.run(&[
        "vault",
        "sync",
        "work",
        "--local-password-file",
        password_file,
        "-o",
        "json",
    ]);
    home.run(&[
        "vault",
        "unlock",
        "work",
        "--for",
        "1m",
        "--local-password-file",
        password_file,
    ]);
    let synced_unlocked = home.run(&["vault", "sync", "work", "-o", "json"]);
    let update_unlocked = home.run(&[
        "vault",
        "update",
        "work",
        "--sync-file",
        home.path().to_str().unwrap(),
        "-o",
        "json",
    ]);
    home.run(&["vault", "lock", "work"]);

    assert!(
        json_error(&local_only).1.contains("--sync-file"),
        "{:?}",
        json_error(&local_only)
    );

    assert_eq!(updated.status.code(), Some(0), "{}", stderr(&updated));
    let place = json_of(&updated)["place"].as_str().unwrap().to_owned();
    assert!(
        place.starts_with("file://") && place.ends_with("work.xkeys"),
        "{place}"
    );
    assert!(folder.join("work.xkeys").exists());
    assert!(
        json_error(&again).1.contains("syncs in"),
        "{:?}",
        json_error(&again)
    );

    assert_eq!(
        synced_locked.status.code(),
        Some(0),
        "{}",
        stderr(&synced_locked)
    );
    assert_eq!(json_of(&synced_locked)["place"], place.as_str());
    assert_eq!(
        synced_unlocked.status.code(),
        Some(0),
        "{}",
        stderr(&synced_unlocked)
    );
    assert!(
        json_error(&update_unlocked)
            .1
            .contains("xxx vault lock work"),
        "{:?}",
        json_error(&update_unlocked)
    );
}

#[test]
fn a_vault_is_deleted_only_when_confirmed() {
    let home = Home::new();
    make_real_vault(&home, "work", &[]);

    let unconfirmed = home.run(&["vault", "delete", "work", "-o", "json"]);
    let still_there = home.run(&["vault", "list", "-o", "name"]);
    let deleted = home.run(&["vault", "delete", "work", "--yes", "-o", "json"]);
    let gone = home.run(&["vault", "list", "-o", "name"]);

    let (code, message) = json_error(&unconfirmed);
    assert_eq!(code, "answer_needed");
    assert!(
        message.contains("only on this computer") && message.contains("--yes"),
        "{message}"
    );
    assert_eq!(stdout(&still_there), "work\n");

    assert_eq!(
        json_of(&deleted),
        serde_json::json!({ "vault": "work", "lost_something": true })
    );
    assert_eq!(stdout(&gone), "");
}

#[test]
fn a_vault_of_this_computer_is_created_and_its_code_opens_it() {
    let home = Home::new();

    let created = home.run_with_stdin(
        &[
            "vault",
            "create",
            "work",
            "--local-password-stdin",
            "-o",
            "json",
            "--yes",
        ],
        "a long local password\n",
    );
    let taken = home.run_with_stdin(
        &[
            "vault",
            "create",
            "work",
            "--local-password-stdin",
            "-o",
            "json",
            "--yes",
        ],
        "a long local password\n",
    );
    let guards = home.run(&["vault", "guard", "list", "work", "-o", "json"]);

    assert_eq!(created.status.code(), Some(0), "{}", stderr(&created));
    let created = json_of(&created);
    assert_eq!(created["vault"], "work");
    assert!(created["place"].is_null());
    let code = created["recovery_code"].as_str().unwrap();
    assert!(
        json_error(&taken).1.contains("there is a vault work"),
        "{:?}",
        json_error(&taken)
    );
    assert_eq!(json_of(&guards)["guards"].as_array().unwrap().len(), 2);

    let code_file = private_file(&home, "work.code", code);
    let unlocked = home.run(&[
        "vault",
        "unlock",
        "work",
        "--for",
        "1m",
        "--with",
        "recovery-code",
        "--recovery-code-file",
        code_file.to_str().unwrap(),
    ]);
    home.run(&["vault", "lock", "work"]);
    assert_eq!(unlocked.status.code(), Some(0), "{}", stderr(&unlocked));
}

#[test]
fn a_vault_is_created_in_a_file_with_a_backup_and_another_computer_imports_it() {
    let home = Home::new();
    let folder = home.path().join("shared");
    let backup = home.path().join("backup");

    let created = home.run(&[
        "vault",
        "create",
        "ci",
        "--sync-file",
        folder.to_str().unwrap(),
        "--no-local-guard",
        "--backup",
        backup.to_str().unwrap(),
        "--backup-recovery-code",
        "-o",
        "json",
        "--yes",
    ]);
    assert_eq!(created.status.code(), Some(0), "{}", stderr(&created));
    let created = json_of(&created);
    let code = created["recovery_code"].as_str().unwrap().to_owned();
    assert!(created["place"].as_str().unwrap().ends_with("ci.xkeys"));
    assert!(folder.join("ci.xkeys").exists());
    assert!(backup.join("ci.xkeys").exists());

    use std::os::unix::fs::PermissionsExt;
    let code_file = backup.join("ci.recovery-code.txt");
    let mode = std::fs::metadata(&code_file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let elsewhere = Home::new();
    let imported = elsewhere.run_with_stdin(
        &[
            "vault",
            "import",
            folder.join("ci.xkeys").to_str().unwrap(),
            "--sync",
            "--recovery-code-stdin",
            "-o",
            "json",
        ],
        &format!("{code}\n"),
    );
    assert_eq!(imported.status.code(), Some(0), "{}", stderr(&imported));
    assert_eq!(json_of(&imported)["synced"], true);
}

#[test]
fn what_nobody_could_answer_here_stops_creating_before_anything_is_made() {
    let home = Home::new();

    let unkept_code = home.run_with_stdin(
        &[
            "vault",
            "create",
            "work",
            "--local-password-stdin",
            "-o",
            "json",
        ],
        "a long local password\n",
    );
    let no_password = home.run(&["vault", "create", "work", "-o", "json", "--yes"]);
    let browser = home.run(&[
        "vault",
        "create",
        "work",
        "--sync-server",
        "--sign-in",
        "github",
        "--no-local-guard",
        "-o",
        "json",
        "--yes",
    ]);
    let no_sign_in = home.run(&[
        "vault",
        "create",
        "work",
        "--sync-server",
        "-o",
        "json",
        "--yes",
    ]);
    let listed = home.run(&["vault", "list", "-o", "name"]);

    assert_eq!(json_error(&unkept_code).0, "answer_needed");
    assert!(json_error(&unkept_code).1.contains("--yes"));
    assert_eq!(json_error(&no_password).0, "answer_needed");
    assert!(
        json_error(&no_password)
            .1
            .contains("--local-password-stdin")
    );
    assert_eq!(json_error(&browser).0, "answer_needed");
    assert!(json_error(&browser).1.contains("need a terminal"));
    assert!(json_error(&no_sign_in).1.contains("--sign-in"));
    assert_eq!(stdout(&listed), "", "nothing was made");
}

#[test]
fn deploy_and_sign_refuse_what_does_not_go_together_before_reaching_anything() {
    let home = Home::new();
    make_real_vault(&home, "work", &["infra"]);

    let markdown_without_preview = home.run(&[
        "mirrorboard",
        "deploy",
        ".",
        "--identity",
        "infra",
        "-o",
        "markdown",
    ]);
    let unknown_infra = home.run(&[
        "mirrorboard",
        "deploy",
        ".",
        "--identity",
        "nobody",
        "--preview",
        "-o",
        "json",
    ]);
    let secret_without_identity = home.run(&[
        "deployment",
        "sign",
        "xsystem.acta.network/7K2F-9QXM-AC5T",
        "--local-password-stdin",
        "-o",
        "json",
    ]);

    assert_eq!(markdown_without_preview.status.code(), Some(1));
    assert!(stderr(&markdown_without_preview).contains("pull request comment of --preview"));
    assert_eq!(json_error(&unknown_infra).0, "identity_not_found");
    assert!(
        json_error(&secret_without_identity)
            .1
            .contains("--identity")
    );
}

#[test]
fn watching_a_deployment_refuses_what_does_not_go_together_before_reaching_any_xsystem() {
    let home = Home::new();

    let watch_without_waiting = home.run(&[
        "deployment",
        "sign",
        "xsystem.acta.network/7K2F-9QXM-AC5T",
        "--watch",
        "--no-wait",
    ]);
    let code_without_its_xsystem =
        home.run(&["deployment", "watch", "7K2F-9QXM-AC5T", "-o", "json"]);
    let refuse_that_watches = home.run(&[
        "deployment",
        "refuse",
        "xsystem.acta.network/7K2F-9QXM-AC5T",
        "--watch",
    ]);

    assert_eq!(watch_without_waiting.status.code(), Some(2));
    assert!(stderr(&watch_without_waiting).contains("--no-wait"));
    assert_eq!(code_without_its_xsystem.status.code(), Some(1));
    assert_eq!(json_error(&code_without_its_xsystem).0, "failed");
    assert!(
        json_error(&code_without_its_xsystem)
            .1
            .contains("names no XSystem")
    );
    assert_eq!(
        refuse_that_watches.status.code(),
        Some(2),
        "a refusal ends the deployment: there is nothing to follow"
    );
}

#[test]
fn started_as_the_provider_xxx_serves_it_and_prints_its_port_first() {
    let home = Home::new();
    let folder = home.path().join("plugins");
    std::fs::create_dir_all(&folder).unwrap();
    let provider = folder.join("pulumi-resource-mirrorboard");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_xxx"), &provider).unwrap();

    let mut served = Command::new(&provider)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut first_line = String::new();
    BufReader::new(served.stdout.take().unwrap())
        .read_line(&mut first_line)
        .unwrap();
    served.kill().unwrap();
    let _ = served.wait();

    let port: u16 = first_line
        .trim()
        .parse()
        .expect("the first line is the port");
    assert!(port > 0);
}

#[test]
fn billing_refuses_what_does_not_go_together_before_reaching_anything() {
    let home = Home::new();

    let two_parts = home.run(&["billing", "record", "list", "--tail", "3", "--all"]);
    let secret_without_identity = home.run(&[
        "billing",
        "usage",
        "show",
        "--local-password-stdin",
        "-o",
        "json",
    ]);
    let unknown_network = home.run(&[
        "billing",
        "dues",
        "show",
        "--network",
        "testnet",
        "-o",
        "json",
    ]);
    let wrong_day = home.run(&["billing", "dues", "show", "--day", "22.11.2026"]);

    assert_eq!(two_parts.status.code(), Some(2));
    assert!(
        json_error(&secret_without_identity)
            .1
            .contains("--identity")
    );
    assert_eq!(json_error(&unknown_network).0, "network_not_found");
    assert_eq!(wrong_day.status.code(), Some(2));
}

#[test]
fn sql_refuses_what_does_not_go_together_before_reaching_anything() {
    let home = Home::new();

    let secret_without_identity = home.run(&[
        "sql",
        "query",
        "1.24.1",
        "select 1",
        "--local-password-stdin",
        "-o",
        "json",
    ]);
    let unknown_network = home.run(&[
        "sql",
        "snapshot",
        "1.24.1",
        "--network",
        "testnet",
        "-o",
        "json",
    ]);
    let statements_and_file = home.run(&["sql", "exec", "1.24.1", "select 1", "--file", "a.sql"]);
    let no_statements = home.run(&["sql", "exec", "1.24.1"]);

    assert!(
        json_error(&secret_without_identity)
            .1
            .contains("--identity")
    );
    assert_eq!(json_error(&unknown_network).0, "network_not_found");
    assert_eq!(statements_and_file.status.code(), Some(2));
    assert_eq!(no_statements.status.code(), Some(2));
}

#[test]
fn git_refuses_what_does_not_go_together_before_reaching_anything() {
    let home = Home::new();

    let secret_without_identity = home.run(&[
        "git",
        "list",
        "1.24.1",
        "--local-password-stdin",
        "-o",
        "json",
    ]);
    let unknown_network = home.run(&[
        "git",
        "list",
        "1.24.1",
        "--network",
        "testnet",
        "-o",
        "json",
    ]);
    let upload_of_nothing = home.run(&["git", "upload", "1.24.1"]);
    let short_message = home.run(&["git", "upload", "1.24.1", "a.txt", "-m", "text"]);

    assert!(
        json_error(&secret_without_identity)
            .1
            .contains("--identity")
    );
    assert_eq!(json_error(&unknown_network).0, "network_not_found");
    assert_eq!(upload_of_nothing.status.code(), Some(2));
    assert_eq!(short_message.status.code(), Some(2));
}

#[test]
fn meta_run_refuses_what_does_not_go_together_before_reaching_anything() {
    let home = Home::new();
    home.add_vault("kacper", &["kacper-dela"]);

    let without_identity = home.run(&["meta", "run", "1.24.1", "library.upload_pdf"]);
    let no_kind = home.run(&[
        "meta",
        "run",
        "1.24.1",
        "upload_pdf",
        "--identity",
        "kacper-dela",
        "-o",
        "json",
    ]);
    let no_value = home.run(&[
        "meta",
        "run",
        "1.24.1",
        "library.upload_pdf",
        "title",
        "--identity",
        "kacper-dela",
        "-o",
        "json",
    ]);
    let unknown_network = home.run(&[
        "meta",
        "run",
        "1.24.1",
        "library.upload_pdf",
        "title=Metacybernetyka",
        "--identity",
        "kacper-dela",
        "--network",
        "testnet",
        "-o",
        "json",
    ]);
    let unknown_identity = home.run(&[
        "meta",
        "run",
        "1.24.1",
        "library.upload_pdf",
        "title=Metacybernetyka",
        "--identity",
        "jan-broniowski",
        "-o",
        "json",
    ]);

    assert_eq!(without_identity.status.code(), Some(2));
    assert!(json_error(&no_kind).1.contains("<KIND>.<OPERATION>"));
    assert!(json_error(&no_value).1.contains("<NAME>=<VALUE>"));
    assert_eq!(json_error(&unknown_network).0, "network_not_found");
    assert_eq!(json_error(&unknown_identity).0, "identity_not_found");
    for output in [&no_kind, &no_value, &unknown_network, &unknown_identity] {
        assert_eq!(output.status.code(), Some(1));
        assert!(!stderr(output).contains("Running"), "{}", stderr(output));
    }
}

#[test]
fn git_starts_the_helper_by_its_name_and_says_how_git_runs_it() {
    let home = Home::new();
    let helper = home.path().join("git-remote-xgit");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_xxx"), &helper).unwrap();

    let started = std::process::Command::new(&helper)
        .env("HOME", home.path())
        .output()
        .unwrap();

    assert!(!started.status.success());
    assert!(started.stdout.is_empty());
    assert!(String::from_utf8_lossy(&started.stderr).contains("git runs it for xgit:// remotes"));
}

#[test]
fn accounts_and_companies_refuse_what_does_not_go_together_before_reaching_anything() {
    let home = Home::new();
    home.add_vault("accounts-ai", &["ai-payer"]);

    let nobody_pays = home.run(&["account", "create", "ai-new", "--vault", "accounts-ai"]);
    let two_payers = home.run(&[
        "account",
        "create",
        "ai-new",
        "--vault",
        "accounts-ai",
        "--registrar",
        "ai-payer",
        "--xsystem",
        "xsystem.acta.network",
    ]);
    let new_identity_without_vault = home.run(&[
        "account",
        "create",
        "ai-new",
        "--registrar",
        "ai-payer",
        "-o",
        "json",
    ]);
    let new_identity_on_unknown_network = home.run(&[
        "account",
        "create",
        "ai-new",
        "--vault",
        "accounts-ai",
        "--registrar",
        "ai-payer",
        "--network",
        "testnet",
        "-o",
        "json",
    ]);
    let update_of_no_key = home.run(&["account", "update", "ai-payer", "--identity", "ai-payer"]);
    let company_without_members = home.run(&[
        "company",
        "create",
        "ai-company-2",
        "--identity",
        "ai-payer",
        "--xsystem",
        "xsystem.acta.network",
        "--threshold",
        "50",
    ]);

    assert_eq!(nobody_pays.status.code(), Some(2));
    assert_eq!(two_payers.status.code(), Some(2));
    let (code, message) = json_error(&new_identity_without_vault);
    assert_eq!(code, "identity_not_found");
    assert!(message.contains("--vault"), "{message}");
    assert_eq!(
        json_error(&new_identity_on_unknown_network).0,
        "network_not_found"
    );
    assert_eq!(update_of_no_key.status.code(), Some(2));
    assert_eq!(company_without_members.status.code(), Some(2));
}

#[test]
fn ci_create_refuses_what_cannot_work_before_making_anything() {
    let home = Home::new();
    home.add_vault("devops-trial", &["deployer"]);
    let not_an_instance = home.path().join("not-an-instance");
    std::fs::create_dir_all(&not_an_instance).unwrap();
    let not_an_instance = not_an_instance.to_str().unwrap();

    let no_xsystem = home.run(&[
        "mirrorboard",
        "ci",
        "create",
        not_an_instance,
        "--identity",
        "deployer",
    ]);
    let unknown_identity = home.run(&[
        "mirrorboard",
        "ci",
        "create",
        not_an_instance,
        "--identity",
        "nobody",
        "--xsystem",
        "xsystem.acta.network",
        "-o",
        "json",
    ]);
    let no_program = home.run(&[
        "mirrorboard",
        "ci",
        "create",
        not_an_instance,
        "--identity",
        "deployer",
        "--xsystem",
        "xsystem.acta.network",
        "--preview",
        "-o",
        "json",
    ]);

    assert_eq!(no_xsystem.status.code(), Some(2));
    assert_eq!(json_error(&unknown_identity).0, "identity_not_found");
    let (_, message) = json_error(&no_program);
    assert!(message.contains("no Pulumi.yaml"), "{message}");
}

#[test]
fn a_deployment_signs_as_its_identity_only_unless_told_to_sign_as_every_unlocked_one() {
    let home = Home::new();

    let help = home.run(&["mirrorboard", "deploy", "--help"]);

    let text = stdout(&help);
    assert!(
        text.contains("--auto-sign-with-unlocked-identities"),
        "{text}"
    );
    assert!(text.contains("Without it only --identity signs"), "{text}");
}

#[test]
fn a_signature_without_its_identity_is_asked_for_and_without_a_terminal_needs_the_flag() {
    let home = Home::new();

    let unnamed = home.run(&[
        "deployment",
        "sign",
        "xsystem.example.network/AAAA-BBBB-CCCC",
        "-o",
        "json",
    ]);
    let both = home.run(&[
        "deployment",
        "refuse",
        "xsystem.example.network/AAAA-BBBB-CCCC",
        "--identity",
        "ai-payer",
        "--auto-sign-with-unlocked-identities",
    ]);

    let (code, message) = json_error(&unnamed);
    assert_eq!(code, "answer_needed");
    assert!(message.contains("--identity <IDENTITY>"), "{message}");
    assert!(
        message.contains("--auto-sign-with-unlocked-identities"),
        "{message}"
    );
    assert_eq!(both.status.code(), Some(2));
}
