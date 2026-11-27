//! `xxx release publish <TAG> --identity <IDENTITY> [--draft]`: the whole release of xxx in one
//! command. GitHub Actions builds the draft (`.github/workflows/release.yml`) with an archive for
//! each system xxx runs on; this computer signs every archive with an identity of a vault
//! (`crate::release_signature`), checks each signature as `xxx update` will, uploads them and
//! publishes the release. The signing key never leaves the vault. GitHub is reached through the
//! `gh` command line, signed in already.
//!
//! The vault's session must be open before the build starts, so a locked vault stops the
//! command at once instead of after the build.

use std::path::Path;
use std::process::Command as Process;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use xkeys_session::Client;

use crate::identity::{ActingIdentityArgs, FoundIdentity, acting_line, find_acting_identity};
use crate::outcome::{CommandError, CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::release_signature::{RELEASE_KEYS, ReleaseSignature, digest};
use crate::session::{self, session_error};

const REPOSITORY: &str = "mirrorboards-cli/cli-xxx";
const WORKFLOW: &str = "release.yml";

/// The archives of a release, one for each system xxx runs on, each signed on its own.
const ARCHIVES: [&str; 2] = ["xxx-macos-arm64.tar.gz", "xxx-linux-x64.tar.gz"];

/// How often the build is asked about while it runs.
const POLL: Duration = Duration::from_secs(20);

pub const PUBLISH_EXAMPLES: &str = "Examples:
  xxx release publish v0.1.0 --identity releaser
  xxx release publish v0.1.0 --identity releaser --draft";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Build, sign and publish a release of xxx: GitHub Actions builds, your identity signs
    #[command(after_long_help = PUBLISH_EXAMPLES)]
    Publish(PublishArguments),
}

#[derive(Debug, Args)]
pub struct PublishArguments {
    /// The release's tag, e.g. v0.1.0; Cargo.toml of cli-xxx on main must carry that version
    #[arg(value_name = "TAG")]
    tag: String,

    #[command(flatten)]
    identity: ActingIdentityArgs,

    /// Sign and upload the signatures, but leave the release a draft to look at first
    #[arg(long)]
    draft: bool,

    #[command(flatten)]
    pub output: OutputArgs,
}

/// What `xxx release publish` came to.
#[derive(Debug, Serialize)]
struct Published {
    tag: String,
    /// The release's page; a draft has none yet.
    url: Option<String>,
    draft: bool,
    /// The public key that signed every archive, compressed secp256k1 in hex.
    signer: String,
    archives: Vec<&'static str>,
}

impl Command {
    pub fn output_format(&self) -> Format {
        match self {
            Self::Publish(arguments) => arguments.output.format,
        }
    }
}

pub fn run(command: &Command) -> CommandResult {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;

    match command {
        Command::Publish(arguments) => runtime.block_on(publish(arguments)),
    }
}

async fn publish(arguments: &PublishArguments) -> CommandResult {
    let tag = &arguments.tag;

    let vaults_directory = xkeys_session::vaults::default_directory()?;
    let found = find_acting_identity(&arguments.identity, &vaults_directory)?;
    eprintln!("{}", acting_line(&found, None));

    let mut session = session::connect(&found.vault).await?;
    let signer = active_key(&mut session, &found).await?;
    drop(session);

    prepare_draft(tag)?;
    let download = tempfile::tempdir().context("cannot make a folder for the archives")?;
    download_archives(tag, download.path())?;

    let mut archive_sha256s = Vec::new();
    for archive in ARCHIVES {
        let archive_sha256 = checked_sha256(&download.path().join(archive))?;
        archive_sha256s.push(archive_sha256);
    }

    // The session is asked again after the build: it may have been locked and opened meanwhile.
    let mut session = session::connect(&found.vault).await?;
    let mut signature_files = Vec::new();
    for (archive, archive_sha256) in ARCHIVES.iter().zip(&archive_sha256s) {
        let signed = digest(tag, archive_sha256);
        let signature = session
            .sign_digest(&found.identity.label, "active", &signed)
            .await
            .map_err(session_error)?;

        let file = ReleaseSignature::new(tag, archive_sha256, &signer, &signature);
        file.check(tag, archive_sha256, RELEASE_KEYS)
            .with_context(|| {
                format!("xxx update would refuse the signature of {archive}; nothing was uploaded")
            })?;
        signature_files.push((archive, file));
    }

    let mut upload = vec![
        "release".to_owned(),
        "upload".to_owned(),
        tag.clone(),
        "-R".to_owned(),
        REPOSITORY.to_owned(),
        "--clobber".to_owned(),
    ];
    for (archive, file) in &signature_files {
        let path = download.path().join(format!("{archive}.sig"));
        write_signature(&path, file)?;
        upload.push(path_text(&path)?.to_owned());
    }
    gh(&upload)?;
    eprintln!("{tag}: {} signed (key {signer})", ARCHIVES.join(" and "));

    let url = match arguments.draft {
        true => None,
        false => {
            let edited = gh(&["release", "edit", tag, "-R", REPOSITORY, "--draft=false"])?;
            Some(edited.trim().to_owned())
        }
    };

    let published = Published {
        tag: tag.clone(),
        url,
        draft: arguments.draft,
        signer,
        archives: ARCHIVES.to_vec(),
    };
    match arguments.output.format {
        Format::Json => print_json(&published)?,
        Format::Text => match &published.url {
            Some(url) => println!("{url}"),
            None => {
                println!("{tag} stays a draft: gh release edit {tag} -R {REPOSITORY} --draft=false")
            }
        },
    }

    Ok(Outcome::Done)
}

/// The identity's `active` key, which signs the archives.
async fn active_key(session: &mut Client, found: &FoundIdentity) -> Result<String, CommandError> {
    let description = session
        .describe_identity(&found.identity.label)
        .await
        .map_err(session_error)?;

    let active = description.keys.iter().find(|key| key.role == "active");
    let Some(active) = active else {
        let missing = anyhow::anyhow!(
            "the identity {} of {} has no active key",
            found.identity.label,
            found.vault
        );
        return Err(missing.into());
    };

    Ok(active.key.clone())
}

enum ReleaseState {
    Missing,
    /// A draft, with the archives it lacks.
    Draft {
        missing: Vec<&'static str>,
    },
    Published,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReleaseView {
    is_draft: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// Makes sure the draft of `tag` exists with every archive: builds it when there is none.
fn prepare_draft(tag: &str) -> Result<()> {
    let state = release_state(tag)?;

    match state {
        ReleaseState::Published => {
            bail!("{tag} is published already");
        }
        ReleaseState::Draft { missing } if missing.is_empty() => {
            eprintln!("{tag}: the draft has its archives; signing them");
        }
        ReleaseState::Draft { missing } => {
            bail!(
                "the draft {tag} has no {}; delete it (gh release delete {tag} -R {REPOSITORY}) and run again",
                missing.join(", ")
            );
        }
        ReleaseState::Missing => {
            build_draft(tag)?;
        }
    }

    Ok(())
}

fn release_state(tag: &str) -> Result<ReleaseState> {
    let output = Process::new("gh")
        .args([
            "release",
            "view",
            tag,
            "-R",
            REPOSITORY,
            "--json",
            "isDraft,assets",
        ])
        .output()
        .context("cannot run gh, the GitHub command line")?;

    let not_found = String::from_utf8_lossy(&output.stderr).contains("release not found");
    if not_found {
        return Ok(ReleaseState::Missing);
    }
    if !output.status.success() {
        bail!(
            "gh release view {tag}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    let view: ReleaseView =
        serde_json::from_slice(&output.stdout).context("gh release view gave no release")?;
    if !view.is_draft {
        return Ok(ReleaseState::Published);
    }

    let missing = missing_archives(&view.assets);

    Ok(ReleaseState::Draft { missing })
}

/// The archives of [`ARCHIVES`] that `assets` lack.
fn missing_archives(assets: &[Asset]) -> Vec<&'static str> {
    ARCHIVES
        .into_iter()
        .filter(|archive| !assets.iter().any(|asset| asset.name == *archive))
        .collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Run {
    database_id: u64,
    status: String,
    conclusion: String,
    url: String,
}

/// Starts the workflow Release for `tag` and waits until it has drafted the release.
fn build_draft(tag: &str) -> Result<()> {
    let known_runs: Vec<u64> = workflow_runs()?.iter().map(|run| run.database_id).collect();

    let version_input = format!("version={tag}");
    gh(&[
        "workflow",
        "run",
        WORKFLOW,
        "-R",
        REPOSITORY,
        "-f",
        &version_input,
    ])?;

    let started = Instant::now();
    let run = loop {
        std::thread::sleep(Duration::from_secs(3));

        let new_run = workflow_runs()?
            .into_iter()
            .find(|run| !known_runs.contains(&run.database_id));
        if let Some(run) = new_run {
            break run;
        }
        if started.elapsed() > Duration::from_secs(60) {
            bail!("the workflow {WORKFLOW} did not start within a minute");
        }
    };
    eprintln!("{tag}: building in GitHub Actions ({})", run.url);

    let run_id = run.database_id.to_string();
    loop {
        std::thread::sleep(POLL);

        let output = gh(&[
            "run",
            "view",
            &run_id,
            "-R",
            REPOSITORY,
            "--json",
            "databaseId,status,conclusion,url",
        ])?;
        let now: Run = serde_json::from_str(&output).context("gh run view gave no run")?;
        if now.status != "completed" {
            continue;
        }
        if now.conclusion != "success" {
            bail!("the build ended with {}: {}", now.conclusion, now.url);
        }

        let minutes = started.elapsed().as_secs() / 60;
        eprintln!("{tag}: built in {minutes} min");

        return Ok(());
    }
}

fn workflow_runs() -> Result<Vec<Run>> {
    let output = gh(&[
        "run",
        "list",
        "-R",
        REPOSITORY,
        "--workflow",
        WORKFLOW,
        "-L",
        "10",
        "--json",
        "databaseId,status,conclusion,url",
    ])?;

    serde_json::from_str(&output).context("gh run list gave no runs")
}

/// The draft's archives and their .sha256 files, into `directory`.
fn download_archives(tag: &str, directory: &Path) -> Result<()> {
    let mut download = vec![
        "release".to_owned(),
        "download".to_owned(),
        tag.to_owned(),
        "-R".to_owned(),
        REPOSITORY.to_owned(),
        "--clobber".to_owned(),
        "-D".to_owned(),
        path_text(directory)?.to_owned(),
    ];
    for archive in ARCHIVES {
        download.push("-p".to_owned());
        download.push(archive.to_owned());
        download.push("-p".to_owned());
        download.push(format!("{archive}.sha256"));
    }

    gh(&download)?;

    Ok(())
}

/// The archive's sha256, checked against the .sha256 the build wrote beside it.
fn checked_sha256(archive: &Path) -> Result<String> {
    let bytes =
        std::fs::read(archive).with_context(|| format!("cannot read {}", archive.display()))?;
    let actual = hex::encode(Sha256::digest(&bytes));

    let sha256_file = archive.with_extension("gz.sha256");
    let written = std::fs::read_to_string(&sha256_file)
        .with_context(|| format!("cannot read {}", sha256_file.display()))?;
    let expected = written.split_whitespace().next().unwrap_or_default();
    if expected != actual {
        bail!("the archive's sha256 is {actual}, its .sha256 says {expected}");
    }

    Ok(actual)
}

fn write_signature(path: &Path, signature: &ReleaseSignature) -> Result<()> {
    let mut text = serde_json::to_string_pretty(signature).context("the signature is no JSON")?;
    text.push('\n');

    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// Runs `gh` and returns what it printed; its error output becomes the error.
fn gh<S: AsRef<str>>(arguments: &[S]) -> Result<String> {
    let arguments: Vec<&str> = arguments.iter().map(AsRef::as_ref).collect();

    let output = Process::new("gh")
        .args(&arguments)
        .output()
        .context("cannot run gh, the GitHub command line")?;
    if !output.status.success() {
        bail!(
            "gh {}: {}",
            arguments.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn path_text(path: &Path) -> Result<&str> {
    path.to_str()
        .with_context(|| format!("{} is not UTF-8", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.to_owned(),
        }
    }

    #[test]
    fn a_draft_lacks_every_archive_it_does_not_carry() {
        let only_macos = [
            asset("xxx-macos-arm64.tar.gz"),
            asset("xxx-macos-arm64.tar.gz.sha256"),
        ];
        let both = [
            asset("xxx-macos-arm64.tar.gz"),
            asset("xxx-linux-x64.tar.gz"),
        ];

        assert_eq!(missing_archives(&only_macos), vec!["xxx-linux-x64.tar.gz"]);
        assert!(missing_archives(&both).is_empty());
        assert_eq!(missing_archives(&[]), ARCHIVES.to_vec());
    }
}
