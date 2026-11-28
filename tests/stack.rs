//! `xxx stack …` run as a person or CI runs it, on a small platform in a HOME of its own, with
//! real vaults and their sessions. Pulumi, Go and kubectl are stand-ins that fail, so nothing is
//! deployed: the tests reach the passphrase, its slots and the refusals before Pulumi. Standard
//! input is empty, so there is never a terminal.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const LOCAL_PASSWORD: &str = "a long local password";

/// A HOME of its own, in /tmp (a socket's path must stay short), with the stand-in programs.
struct Home {
    directory: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("xxx")
            .tempdir_in("/tmp")
            .unwrap();
        let home = Self { directory };

        let programs = home.path().join("bin");
        std::fs::create_dir_all(&programs).unwrap();
        for program in ["pulumi", "go", "kubectl"] {
            write_program(
                &programs.join(program),
                "#!/bin/sh\necho \"$0: a stand-in\" >&2\nexit 1\n",
            );
        }

        home
    }

    fn path(&self) -> &Path {
        self.directory.path()
    }

    /// A real vault with `identities`, and a file only its owner reads with its local password.
    fn make_vault(&self, name: &str, identities: &[&str]) -> PathBuf {
        let vaults_root = self.path().join(".config/xkeys/vaults");
        xkeys_xxx_cli::testing::make_vault(&vaults_root, name, LOCAL_PASSWORD, identities).unwrap();

        let file = self.path().join(format!("{name}.password"));
        std::fs::write(&file, format!("{LOCAL_PASSWORD}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();

        file
    }

    fn run(&self, arguments: &[&str]) -> Output {
        let path = format!("{}:/usr/bin:/bin", self.path().join("bin").display());

        Command::new(env!("CARGO_BIN_EXE_xxx"))
            .args(arguments)
            .env("HOME", self.path())
            .env("PATH", path)
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_RUNTIME_DIR")
            .env_remove("PULUMI_CONFIG_PASSPHRASE")
            .env_remove("COMPLETE")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

fn write_program(file: &Path, script: &str) {
    std::fs::write(file, script).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The platform `trial`: the bootstrap group `boot` (stack `state`, asks nothing) and the group
/// `apps` (stacks `web` and `db`, confirms each stack's changes).
fn make_platform(root: &Path) {
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };

    write(
        "platform.yaml",
        "name: trial\nstack: prod\nbootstrap: boot\ngroups:\n  - boot\n  - apps\n",
    );
    write(
        "boot/deploy.yaml",
        "confirm: false\nstacks:\n  - name: state\n",
    );
    write("boot/state/Pulumi.yaml", "name: trial-state\nruntime: go\n");
    write("apps/deploy.yaml", "stacks:\n  - name: web\n  - name: db\n");
    write("apps/web/Pulumi.yaml", "name: trial-web\nruntime: go\n");
    write("apps/db/Pulumi.yaml", "name: trial-db\nruntime: go\n");
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn json_of(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The error object of `-o json`: (code, message).
fn json_error(output: &Output) -> (String, String) {
    let object = json_of(output);
    let code = object["error"]["code"].as_str().unwrap().to_owned();
    let message = object["error"]["message"].as_str().unwrap().to_owned();

    (code, message)
}

fn session_of(home: &Home, vault: &str) -> serde_json::Value {
    let listed = home.run(&["vault", "list", "-o", "json"]);
    let vaults = json_of(&listed)["vaults"].as_array().unwrap().clone();

    let found = vaults.into_iter().find(|entry| entry["name"] == vault);

    found.unwrap()["session"].clone()
}

#[test]
fn a_platform_gets_its_passphrase_for_one_identity_and_its_slots_change_hands() {
    let home = Home::new();
    let infra_password = home.make_vault("infra", &["deployer"]);
    let ci_password = home.make_vault("ci", &["ci-deployer"]);
    let root = home.path().join("trial");
    make_platform(&root);
    let root_text = root.to_str().unwrap();

    let initialized = home.run(&[
        "stack",
        "init",
        root_text,
        "--identity",
        "deployer",
        "--local-password-file",
        infra_password.to_str().unwrap(),
        "-o",
        "json",
    ]);

    assert_eq!(
        initialized.status.code(),
        Some(0),
        "{}",
        stderr(&initialized)
    );
    let report = json_of(&initialized);
    assert_eq!(report["platform"], "trial");
    assert_eq!(report["created"], true);
    assert_eq!(report["slots"], serde_json::json!(["xkeys:infra/deployer"]));
    // The steps name the platform's root as the engine found it, with its links resolved.
    let found_root = root.canonicalize().unwrap();
    let found_root = found_root.display();
    let first_step =
        format!("xxx stack configure {found_root}/boot && xxx stack deploy {found_root}/boot");
    assert_eq!(report["next"], serde_json::json!([first_step]));
    assert!(stderr(&initialized).starts_with("as deployer (infra)\n"));
    assert!(
        session_of(&home, "infra").is_null(),
        "init locks the vault it opened"
    );
    // The vault was open for init only: in a directory of its own, gone with the session, and
    // never among the sessions every program finds.
    let xkeys = std::fs::read_dir(home.path().join(".xkeys")).unwrap();
    let left: Vec<String> = xkeys
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("command-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    assert!(!home.path().join(".xkeys/sessions/infra.sock").exists());
    assert!(home.path().join(".xkeys/sessions/infra.log").exists());

    // Without --identity, the one slot whose vault is on this computer opens the passphrase.
    let apps = format!("{root_text}/apps");
    let taken = home.run(&[
        "stack",
        "env",
        &apps,
        "--local-password-file",
        infra_password.to_str().unwrap(),
    ]);
    assert!(
        stderr(&taken).starts_with(
            "as deployer (infra), the only XKeys slot of trial whose vault is on this computer\n"
        ),
        "{}",
        stderr(&taken)
    );

    // The passphrase opens only with a slot whose vault's session runs.
    let ci_password = ci_password.to_str().unwrap();
    let refused = home.run(&[
        "stack",
        "passphrase",
        "add",
        "ci-deployer",
        root_text,
        "--local-password-file",
        ci_password,
    ]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        stderr(&refused).contains("open the vault of one of infra/deployer"),
        "{}",
        stderr(&refused)
    );
    assert!(
        !stderr(&refused).contains("opening it for this command only"),
        "a refused add opens no vault: {}",
        stderr(&refused)
    );
    assert!(session_of(&home, "ci").is_null());

    let infra_password = infra_password.to_str().unwrap();
    let unlocked = home.run(&[
        "vault",
        "unlock",
        "infra",
        "--for",
        "2m",
        "--local-password-file",
        infra_password,
    ]);
    assert_eq!(unlocked.status.code(), Some(0), "{}", stderr(&unlocked));

    let added = home.run(&[
        "stack",
        "passphrase",
        "add",
        "ci-deployer",
        root_text,
        "--local-password-file",
        ci_password,
        "-o",
        "json",
    ]);
    let twice = home.run(&["stack", "passphrase", "add", "ci-deployer", root_text]);
    let listed = home.run(&["stack", "passphrase", "list", root_text, "-o", "json"]);
    let names = home.run(&["stack", "passphrase", "list", root_text, "-o", "name"]);

    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    let added = json_of(&added);
    assert_eq!(added["identity"], "ci-deployer");
    assert_eq!(added["vault"], "ci");
    assert_eq!(added["of"], "trial");
    assert!(
        root.join(".stacks/passphrase/xkeys-ci.ci-deployer.json")
            .is_file()
    );
    assert!(
        session_of(&home, "ci").is_null(),
        "the new identity's vault is locked again"
    );

    assert_eq!(twice.status.code(), Some(1));
    assert!(stderr(&twice).contains("has a slot of the passphrase of trial already"));

    let slots = json_of(&listed)["slots"].clone();
    assert_eq!(slots[0]["name"], "ci/ci-deployer");
    assert_eq!(slots[0]["session_running"], false);
    assert_eq!(slots[1]["name"], "infra/deployer");
    assert_eq!(slots[1]["session_running"], true);
    assert_eq!(
        stdout(&names),
        "xkeys:ci/ci-deployer\nxkeys:infra/deployer\n"
    );

    // With two slots whose vaults are here, only a terminal or --identity chooses.
    let two_here = home.run(&["stack", "env", &apps, "-o", "json"]);
    let (code, message) = json_error(&two_here);
    assert_eq!(code, "answer_needed");
    assert!(
        message.contains("are ci/ci-deployer, infra/deployer. Which one opens the passphrase?"),
        "{message}"
    );
    assert!(
        message.contains("--identity <IDENTITY> answers it"),
        "{message}"
    );

    // A slot is removed by its identity's name; the last one stays.
    let removed = home.run(&[
        "stack",
        "passphrase",
        "remove",
        "deployer",
        root_text,
        "-o",
        "json",
    ]);
    let last = home.run(&["stack", "passphrase", "remove", "ci-deployer", root_text]);

    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    assert_eq!(
        json_of(&removed),
        serde_json::json!({ "identity": "deployer", "vault": "infra", "of": "trial" })
    );
    assert_eq!(last.status.code(), Some(1));
    assert!(
        stderr(&last).contains("is the last slot of trial"),
        "{}",
        stderr(&last)
    );

    home.run(&["vault", "lock", "infra"]);
}

#[test]
fn what_nobody_could_answer_stops_a_stack_command_before_the_passphrase_opens() {
    let home = Home::new();
    let root = home.path().join("trial");
    make_platform(&root);
    let root_text = root.to_str().unwrap();
    let stack = root.join("apps/web");
    let stack_text = stack.to_str().unwrap();

    let confirming = home.run(&["stack", "deploy", root_text, "-o", "json"]);
    let no_key = home.run(&["stack", "deploy", root_text, "--preview", "-o", "json"]);
    let destroy = home.run(&["stack", "destroy", stack_text, "-o", "json"]);
    let unprotect = home.run(&["stack", "destroy", stack_text, "--unprotect", "-o", "json"]);
    let change = home.run(&[
        "stack",
        "configure",
        root_text,
        "--change",
        "nope",
        "-o",
        "json",
    ]);
    let values_file = home.path().join("values.yaml");
    std::fs::write(&values_file, "nope: a value\n").unwrap();
    std::fs::set_permissions(&values_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let values = home.run(&[
        "stack",
        "configure",
        root_text,
        "--values",
        values_file.to_str().unwrap(),
        "-o",
        "json",
    ]);
    let lock_of_a_group = home.run(&["stack", "lock", "delete", &format!("{root_text}/apps")]);
    let lock = home.run(&["stack", "lock", "delete", stack_text, "-o", "json"]);
    let outside = home.run(&["stack", "deploy", home.path().to_str().unwrap(), "--yes"]);

    let (code, message) = json_error(&confirming);
    assert_eq!(code, "answer_needed");
    assert!(
        message.contains("apps asks to confirm each stack's changes"),
        "{message}"
    );
    assert!(message.contains("--yes"), "{message}");

    let (code, message) = json_error(&no_key);
    assert_eq!(code, "answer_needed");
    assert!(message.contains("--identity <IDENTITY>"), "{message}");

    let (code, message) = json_error(&destroy);
    assert_eq!(code, "answer_needed");
    assert!(
        message.contains("This destroys every resource of apps/web on trial"),
        "{message}"
    );

    let (code, message) = json_error(&unprotect);
    assert_eq!(code, "answer_needed");
    assert!(
        message.contains("of apps/web on trial, the protected ones too"),
        "{message}"
    );

    let (_, message) = json_error(&change);
    assert!(
        message.contains("no stack of boot, apps asks for nope"),
        "{message}"
    );

    let (_, message) = json_error(&values);
    assert!(
        message.contains("no stack of boot, apps asks for nope"),
        "a value no stack asks for is refused before the passphrase opens: {message}"
    );

    assert_eq!(lock_of_a_group.status.code(), Some(1));
    assert!(stderr(&lock_of_a_group).contains("a lock belongs to one stack"));

    let (code, message) = json_error(&lock);
    assert_eq!(code, "answer_needed");
    assert!(
        message.contains("removes the lock of apps/web"),
        "{message}"
    );

    assert_eq!(outside.status.code(), Some(1));
    assert!(
        stderr(&outside).contains("is in no platform"),
        "{}",
        stderr(&outside)
    );
}

#[test]
fn an_instance_s_slots_are_listed_and_a_slot_needs_one_that_opens() {
    let home = Home::new();
    let password = home.make_vault("ci", &["ci-deployer"]);
    let instance = home.path().join("instance");
    std::fs::create_dir_all(&instance).unwrap();
    std::fs::write(
        instance.join("Pulumi.yaml"),
        "name: trial-instance\nruntime: rust\n",
    )
    .unwrap();
    let instance_text = instance.to_str().unwrap();

    let listed = home.run(&["stack", "passphrase", "list", instance_text, "-o", "json"]);
    let added = home.run(&[
        "stack",
        "passphrase",
        "add",
        "ci-deployer",
        instance_text,
        "--local-password-file",
        password.to_str().unwrap(),
    ]);

    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    assert_eq!(
        json_of(&listed),
        serde_json::json!({ "of": "trial-instance", "slots": [] })
    );
    assert_eq!(added.status.code(), Some(1));
    assert!(
        stderr(&added).contains("trial-instance has no XKeys slot to open its passphrase with"),
        "{}",
        stderr(&added)
    );
}
