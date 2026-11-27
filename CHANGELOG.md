# Changelog

Every change of `xxx` is written here under **Unreleased** as it lands; a release moves those
lines under its version, and the section becomes the notes of the GitHub release. The format is
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The shared layer of every command (cli-spec xxx.typ): exit codes 0, 1, 2 and 3; with `-o json`
  one JSON object on standard output, an error as `{"error": {"code", "message"}}`;
  `--identity <IDENTITY>` and `--vault <VAULT>`, found in the vaults' catalogs without a
  password; `--network <NAME>` with `~/.config/mirrorboards/networks.toml`; questions only at a
  terminal, else an error that names the flag; the secret flags `--<secret>-stdin|-file`.
- xxx signs with the session a vault has open, whichever program opened it (today `xx`), and
  never stops or restarts it. A session that does not know a request of xxx ends the command
  with `session_outdated`.
- `xxx version [-o json]`.
- `xxx update [TAG] [--check] [-o json]`: the newest release, or the release `TAG`, checked by
  its sha256 and its signature before this program is replaced.
- `xxx completion <SHELL>`: Tab completion for fish, zsh and bash, with this computer's vaults,
  identities and networks.
- `xxx release publish <TAG> --identity <IDENTITY> [--vault <VAULT>] [--draft]`: GitHub Actions
  builds `xxx-macos-arm64` and `xxx-linux-x64`, the identity signs every archive, and the
  release is published. The vault's session must be open before the build.
