//! `xxx update [TAG] [--check]`: this program replaced by its newest release, or by the release
//! `TAG`. Releases live in the public repository mirrorboards-cli/cli-xxx, tagged `v<version>`,
//! each with an archive for every system xxx runs on, `xxx-<os>-<arch>.tar.gz`, its `.sha256`
//! and its `.sig`. This program takes the archive of its own system and processor.
//!
//! The archive is checked against its sha256 and its signature before anything changes, and
//! this program is swapped by renaming the new one into its place, so a failure leaves the old
//! one whole. The checksum guards against a broken download; the signature, made with a key
//! built into this program, against someone who takes over the repository.

use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};
use clap::Args;
use self_update::backends::github::ReleaseList;
use self_update::update::{Release, ReleaseAsset};
use self_update::{ArchiveKind, Compression, Download, Extract};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::outcome::{CommandResult, Outcome};
use crate::output::{Format, OutputArgs, print_json};
use crate::release_signature::{RELEASE_KEYS, ReleaseSignature};

const REPOSITORY_OWNER: &str = "mirrorboards-cli";
const REPOSITORY_NAME: &str = "cli-xxx";
const PROGRAM: &str = "xxx";

/// Pulumi's Rust language host, which a release carries beside xxx and `mirrorboard deploy` puts
/// first in Pulumi's PATH. Releases before 0.2.0 carry xxx alone.
const LANGUAGE_HOST: &str = "pulumi-language-rust";

pub const EXAMPLES: &str = "Examples:
  xxx update
  xxx update --check
  xxx update v0.1.0";

#[derive(Debug, Args)]
pub struct Arguments {
    /// The release to install instead of the newest, e.g. v0.1.0
    #[arg(value_name = "TAG")]
    tag: Option<String>,

    /// Only say whether a newer release is out; change nothing
    #[arg(long, conflicts_with = "tag")]
    check: bool,

    #[command(flatten)]
    pub output: OutputArgs,
}

/// What `xxx update` came to.
#[derive(Debug, Serialize)]
struct Updated {
    /// The version this program had.
    from: String,
    /// The release chosen.
    to: String,
    /// Whether this program was replaced now.
    replaced: bool,
}

pub fn run(arguments: &Arguments) -> CommandResult {
    let current = env!("CARGO_PKG_VERSION");
    let asset_name = asset_name()?;

    let releases = ReleaseList::configure()
        .repo_owner(REPOSITORY_OWNER)
        .repo_name(REPOSITORY_NAME)
        .build()
        .and_then(|list| list.fetch())
        .context("cannot ask GitHub for the releases of xxx")?;
    let release = chosen_release(&releases, arguments.tag.as_deref())?;
    let target = release.version.trim_start_matches('v').to_owned();

    let newer = self_update::version::bump_is_greater(current, &target).unwrap_or(false);
    let asked_for_another = arguments.tag.is_some() && target != current;
    let replaces = !arguments.check && (newer || asked_for_another);

    if replaces {
        install(release, &asset_name)?;
    }

    let updated = Updated {
        from: current.to_owned(),
        to: target,
        replaced: replaces,
    };
    match arguments.output.format {
        Format::Json => print_json(&updated)?,
        Format::Text => println!("{}", line_of(&updated, newer)),
    }

    Ok(Outcome::Done)
}

/// `xxx-macos-arm64.tar.gz`: the archive of this system and processor.
fn asset_name() -> Result<String> {
    let os = match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        other => bail!("xxx has no releases for {other}"),
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => bail!("xxx has no releases for the processor {other}"),
    };

    Ok(format!("{PROGRAM}-{os}-{arch}.tar.gz"))
}

/// The release tagged `tag`, else the newest one.
fn chosen_release<'a>(releases: &'a [Release], tag: Option<&str>) -> Result<&'a Release> {
    let Some(tag) = tag else {
        return releases
            .first()
            .context("mirrorboards-cli/cli-xxx has no releases yet");
    };

    let wanted = tag.trim_start_matches('v');
    releases
        .iter()
        .find(|release| release.version.trim_start_matches('v') == wanted)
        .with_context(|| format!("mirrorboards-cli/cli-xxx has no release {tag}"))
}

/// Downloads the archive, its checksum and its signature, checks them, and swaps this program
/// for the one in the archive.
fn install(release: &Release, asset_name: &str) -> Result<()> {
    let work = self_update::TempDir::new().context("cannot make a temporary folder")?;
    let archive = work.path().join(asset_name);

    eprintln!("downloading {asset_name} of {} …", release.version);
    let archive_asset = asset_of(release, asset_name)?;
    let mut archive_file = std::fs::File::create(&archive)
        .with_context(|| format!("cannot write {}", archive.display()))?;
    download(archive_asset, &mut archive_file)?;

    let checksum_asset = asset_of(release, &format!("{asset_name}.sha256"))?;
    let mut checksum = Vec::new();
    download(checksum_asset, &mut checksum)?;
    let archive_sha256 = check_sha256(&archive, &checksum)?;
    eprintln!("sha256 ok");

    let signature_asset = asset_of(release, &format!("{asset_name}.sig"))
        .context("the release is not signed, and xxx installs only signed releases")?;
    let mut signature_text = Vec::new();
    download(signature_asset, &mut signature_text)?;
    let signature: ReleaseSignature =
        serde_json::from_slice(&signature_text).context("the release's signature is no JSON")?;
    signature.check(&release.version, &archive_sha256, RELEASE_KEYS)?;
    eprintln!("signature ok ({})", signature.signer);

    Extract::from_source(&archive)
        .archive(ArchiveKind::Tar(Some(Compression::Gz)))
        .extract_file(work.path(), PROGRAM)
        .context("the archive holds no xxx")?;
    let new_program = work.path().join(PROGRAM);

    self_update::self_replace::self_replace(&new_program).map_err(|error| {
        let denied = error.kind() == std::io::ErrorKind::PermissionDenied;
        match denied {
            true => anyhow::anyhow!(
                "this program cannot be replaced where it is, without rights there: sudo xxx update"
            ),
            false => anyhow::anyhow!("cannot replace this program: {error}"),
        }
    })?;

    let carries_language_host = Extract::from_source(&archive)
        .archive(ArchiveKind::Tar(Some(Compression::Gz)))
        .extract_file(work.path(), LANGUAGE_HOST)
        .is_ok();
    if carries_language_host {
        let program = std::env::current_exe().context("the path of this program is unknown")?;
        put_beside(&work.path().join(LANGUAGE_HOST), &program)
            .with_context(|| format!("xxx was updated, but {LANGUAGE_HOST} beside it was not"))?;
    }

    Ok(())
}

/// Puts `file` beside `program` under its own name. It is copied in under another name and
/// renamed, so a failure leaves the one there whole, and a running copy keeps its own file.
fn put_beside(file: &Path, program: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let name = file
        .file_name()
        .with_context(|| format!("{} has no file name", file.display()))?
        .to_string_lossy()
        .into_owned();
    let destination = program.with_file_name(&name);
    let incoming = program.with_file_name(format!(".{name}.incoming"));

    std::fs::copy(file, &incoming).map_err(|error| {
        let denied = error.kind() == std::io::ErrorKind::PermissionDenied;
        match denied {
            true => anyhow::anyhow!(
                "{name} cannot be written beside this program, without rights there: sudo xxx update"
            ),
            false => anyhow::anyhow!("cannot write {}: {error}", incoming.display()),
        }
    })?;
    std::fs::set_permissions(&incoming, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("cannot make {} runnable", incoming.display()))?;
    std::fs::rename(&incoming, &destination)
        .with_context(|| format!("cannot put {name} in place of {}", destination.display()))?;

    Ok(())
}

fn asset_of<'a>(release: &'a Release, name: &str) -> Result<&'a ReleaseAsset> {
    release
        .assets
        .iter()
        .find(|asset| asset.name == name)
        .with_context(|| format!("release {} has no {name}", release.version))
}

/// Downloads `asset` into `into`; GitHub gives the file itself for `Accept: application/octet-stream`.
fn download(asset: &ReleaseAsset, into: &mut impl std::io::Write) -> Result<()> {
    let accept = reqwest::header::ACCEPT;
    let octet_stream = "application/octet-stream"
        .parse()
        .expect("a valid header value");

    Download::from_url(&asset.download_url)
        .set_header(accept, octet_stream)
        .download_to(into)
        .with_context(|| format!("cannot download {}", asset.name))
}

/// The archive's sha256 must be the first word of the checksum file; returns it.
fn check_sha256(archive: &Path, checksum_file: &[u8]) -> Result<String> {
    let text = String::from_utf8_lossy(checksum_file);
    let expected = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();

    let mut bytes = Vec::new();
    std::fs::File::open(archive)
        .and_then(|mut file| file.read_to_end(&mut bytes))
        .with_context(|| format!("cannot read {}", archive.display()))?;
    let actual = hex::encode(Sha256::digest(&bytes));

    if actual != expected {
        bail!(
            "the download's sha256 is {actual}, but the release says {expected}; nothing was changed"
        );
    }

    Ok(actual)
}

fn line_of(updated: &Updated, newer: bool) -> String {
    let from = &updated.from;
    let to = &updated.to;

    match (updated.replaced, newer) {
        (true, _) => format!("xxx: updated from {from} to {to}"),
        (false, true) => format!("xxx {from}: {to} is out; xxx update installs it"),
        (false, false) => format!("xxx {from}: nothing to update"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checksum_must_match() {
        let directory = tempfile::tempdir().unwrap();
        let archive = directory.path().join("xxx.tar.gz");
        std::fs::write(&archive, b"archive").unwrap();
        let right = format!("{}  xxx.tar.gz\n", hex::encode(Sha256::digest(b"archive")));

        assert!(check_sha256(&archive, right.as_bytes()).is_ok());
        assert!(check_sha256(&archive, b"0000  xxx.tar.gz").is_err());
    }

    #[test]
    fn the_language_host_goes_beside_the_program_in_place_of_the_old_one() {
        use std::os::unix::fs::PermissionsExt;

        let installed = tempfile::tempdir().unwrap();
        let unpacked = tempfile::tempdir().unwrap();
        let program = installed.path().join("xxx");
        std::fs::write(&program, b"xxx").unwrap();
        std::fs::write(installed.path().join(LANGUAGE_HOST), b"old host").unwrap();
        let new_host = unpacked.path().join(LANGUAGE_HOST);
        std::fs::write(&new_host, b"new host").unwrap();

        put_beside(&new_host, &program).unwrap();

        let beside = installed.path().join(LANGUAGE_HOST);
        assert_eq!(std::fs::read(&beside).unwrap(), b"new host");
        let mode = std::fs::metadata(&beside).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    #[test]
    fn this_system_names_its_archive() {
        let name = asset_name().unwrap();

        assert!(
            name.starts_with("xxx-") && name.ends_with(".tar.gz"),
            "{name}"
        );
    }
}
