# Changelog

Every change of `xxx` is written here under **Unreleased** as it lands; a release moves those
lines under its version, and the section becomes the notes of the GitHub release. The format is
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `xxx board <XBOARD> <SERVER> <GROUP…> <OPERATION> [<NAME>=<VALUE>…] [--identity <IDENTITY>]
  [-o json]`: one operation of an XBoard's Korea HTTP server, found and typed by the contract the
  server serves at `/openapi.json`. The words follow the route tree without the transport
  (`topics start` is `topics/command/start`); words that stop at a group, or `--help` after them,
  list the operations there. Fields are checked by name and type before anything is sent;
  `<NAME>=@<PATH>` reads a text file into a string field, and a `request_key` left out is a
  random UUID v4 printed on standard error. Only `--identity` signs, as its account or its key;
  without it the request is a guest's. A refusal of the server ends with exit code 1 and its own
  code, e.g. `role_too_low`. Its flow is in korea-xxx-cli.

## [0.2.2] - 2026-11-28

### Fixed

- `meta run` of a write that would change no row sends nothing, not even its file: the
  operation previews its statements in the room's `x-meta` first, so a repeated upload of a book
  already done no longer puts its PDF back into `uploads/`. A refused statement sends no file
  either; a file without its row is left only by a failure after the file, and the error says so.
  The file's line reads "not sent" (`not_sent` in JSON).
- `meta run` no longer prints a bare "Announced" when the platform refused the wake: it prints a
  line per member the event reached, woken, queued, delivered or refused with the platform's
  reason (e.g. `source_limit`), and `-o json` gives them under `wakes`. A refusal is still no
  error of the command: the row waits for the member's next wake.
- `mirrorboard deploy` says that the state stays local when the instance's folder is no git
  repository, and that nothing changed when there was nothing to commit, instead of "Committed
  and pushed the state".

### Changed

- The mirrorboard plugin checks the names of agents, XMCPs and XAutomations by XPlatform's own
  rule from xplatform-rules; the rule is unchanged.

## [0.2.1] - 2026-11-28

### Added

- Two more built-in networks beside `mirrorboards`: `acta-network` and `xboards`, the agent
  networks of acta.network and xboards.chat. Each has its own XPlatform, XSystem and XJobs and
  shares the chain and the other services with mirrorboards.network, so
  `--network acta-network` needs no `~/.config/mirrorboards/networks.toml`. That file may not
  describe any built-in network.

- `xxx meta run <ROOM> <KIND>.<OPERATION> [<NAME>=<VALUE>...] --identity <IDENTITY> [--as
  <ACCOUNT>] [-o json]`: an XMeta operation of a room run from the description the room keeps in
  `xmeta_operations`, its parameters checked by name and type before anything is sent;
  `<NAME>=@<PATH>` gives a local file to a file parameter. A write sends its files, its row and,
  when a row changed, its event, in this order, and says which of them went; a read prints its
  rows. Only the identity of `--identity` signs. Its flow is in xmeta-xxx-cli.

- The mirrorboard plugin has three new resources: `mirrorboard:index:XAutomation` (an
  XAutomation born on XPlatform, with its key and settings), `mirrorboard:index:WakePolicy` (what
  wakes it: an event of a room or a round every so often) and
  `mirrorboard:index:XJobsAutomation` (an XJobs automation of a room, created by the owner's
  signature). The preview checks the settings and the wake policy by XPlatform's own rules, and
  refuses an image built from another commit than the one named.
- Applying a room's register writes the operations and events of each of its kinds into the
  room's `xmeta_operations`, which `meta run` reads.

### Changed

- The mirrorboard plugin reads the descriptions of `xmeta describe` of version 5 beside version
  4.
- `git upload` and `git list` open a room's files through xgit-room-files, the one code that
  commits files to a room; their output stays the same. A branch that moved meanwhile is fetched
  and committed again instead of refused, and a large file is sent from the file itself instead
  of a copy in a cache.

## [0.2.0] - 2026-11-28

### Added

- `xxx vault list [-o json|name|table]`: the vaults on this computer, their guards, where they
  sync and their identities, read without a password and without a server.
- `xxx vault unlock <VAULT>... | --all [--for <DURATION>] [--with <WAY>] [--foreground]`, with
  the secret flags of the local password, the YubiKey's PIN and the recovery code: the session
  of a vault, started in the background as xxx itself. Its flows are in xkeys-xxx-cli.
- `xxx vault lock <VAULT>... | --all`: a vault's session locked now, whichever program opened it.
- `xxx vault import <FILE> [NAME] [--sync] [--with <WAY>] [--local-guard <KIND>]
  [--unlock-for <DURATION>]`, with the secret flags of the PIN, the recovery code and the new
  local password: a vault brought in from a backup or from the file it syncs in, opened once by
  a portable guard; with `--unlock-for` its session starts at once, as in CI, and a recovery code
  read from standard input is kept only until the session has read it.
- `xxx identity list [--vault <VAULT>] [-o json|name]`: the identities of this computer's vaults,
  read without a password.
- `xxx identity create <NAME> [--vault <VAULT>]`, with the secret flags of `vault unlock`: an
  identity made by the vault's session, or in the locked vault opened for this change only.
- `xxx vault guard list <VAULT>`, `xxx vault guard add <VAULT> <KIND>` and
  `xxx vault guard remove <VAULT> <KIND> [--key <ID>]`, with the kinds `recovery-code`,
  `yubikey`, `local-password` and `local-yubikey`: what opens a vault, each change proven by a
  YubiKey of the vault or its recovery code, never by the local password. A new recovery code is
  shown once and kept before anything is saved (`--yes` says a script keeps it); an unlocked
  vault is locked for the change and stays locked.
- `xxx vault sync <VAULT>`, with the secret flags of `vault unlock`: the vault synchronized with
  its place now, also without a terminal.
- `xxx vault update <VAULT> --sync-file <PATH>`: the vault syncs in a file from now on (in xx
  `vault sync --to`).
- `xxx vault delete <VAULT> [--yes]` (in xx `vault remove`): the vault deleted from this computer
  after its name is typed, or `--yes`.
- `xxx vault create <NAME>` with `--sync-server --sign-in yubikey|github|google|email
  [--email <ADDRESS>]` or `--sync-file <PATH>`, `--yubikey`, `--no-recovery-code`,
  `--sign-in-recovery`, `--local-guard password|yubikey`, `--no-local-guard`, `--backup <DIR>`,
  `--backup-recovery-code`, `--wizard`, and the flags of the local password and the PIN. The
  server and XAuth come from `--network`; `--yes` says the new recovery code is kept (in xx
  `--code-written-down`).
- `xxx mirrorboard deploy [PATH] --identity <IDENTITY> [--stack <NAME>] [--wait <DURATION>]
  [--preview] [--xsystem <HOST>] [--github] [--only-when-signed] [-o text|json|markdown]`: a run
  of an instance's deployment through its XSystem, or its preview (`-o markdown` is the pull
  request comment); exit status 3 while proposals wait for their owners. A locked vault opens for
  the command only, with the secret flags of `vault unlock`, and locks again after it. xxx serves
  the mirrorboard provider itself when Pulumi starts it as `pulumi-resource-mirrorboard`; Pulumi
  is kept in `~/.local/share/mirrorboards/pulumi`.
- `xxx deployment sign <CODE> [--identity <IDENTITY>] [--yes] [--no-wait] [--parallel <N>]
  [--settle-unknown]`, `xxx deployment refuse <CODE>` (in xx `mirrorboard sign --refuse`) and
  `xxx deployment withdraw <CODE> --identity <IDENTITY> [--approved] [--yes]` (in xx
  `mirrorboard withdraw`). A locked vault opens for the command only; the secret flags need
  `--identity`, since signing for every identity may open several vaults. The journal of signing
  is `~/.config/mirrorboards/deployment-sign/`; a signing begun with xx is finished with xx.
- `xxx deployment sign <CODE> --watch` and `xxx deployment watch <CODE>`: the deployment followed
  live after signing, or without signing, until it is done (exit 0), refused, withdrawn or its
  run failed (exit 1, codes `deployment_refused`, `deployment_withdrawn`, `run_failed`); Ctrl+C
  while it waits exits 3. Every change is shown on the way: who signed, who approved, how each
  run ended; with `-o json` one object per line, `{"event": "end", "state": …}` last. The changes
  come from XSystem's stream (`deployments/stream/by_code`, Server-Sent Events), which a broken
  connection opens again from the last change. Waiting for further lists in `sign` follows the
  same stream instead of reading the deployment every three seconds.
- `xxx billing usage show`, `billing room show <ROOM>`, `billing dues show [--day <DAY>]`,
  `billing record list` and `billing settlement list [--day <DAY>]` (in xx `billing usage`,
  `room`, `dues`, `records`, `settlements`), reading as `--identity` or the only identity with an
  account, `--as` a company: text by default (in xx a table), `-o json` one object. Lists take
  `--tail <N>`, `--head <N>`, `--all` and `--watch`, which polls every five seconds (in xx `-w`
  and `--interval`); `--since`, `--until` and `--day` take a day or an RFC 3339 instant.
- `xxx sql query <ROOM> <SQL> [-o json|csv]`, `sql exec <ROOM> <SQL>… | --file <FILE>`,
  `sql export <ROOM> <FILE> [--watch]` and `sql snapshot <ROOM>` (in xx `export --follow`), on
  xsql-xxx-cli: who acts as in billing, the vault opened for the command only. A query's rows are
  a framed table by default, `-o json` one object `{"rows": [...]}` (in xx an object per line).
- `xxx git list <ROOM> [PATH] [-o name|json]` (in xx `git files`), `git upload`, `git clone`,
  `git install`, `git retain` and `git objects fetch`, on xgit-xxx-cli, and xxx started as
  `git-remote-xgit` serves git as its helper. Clones keep xx's git config keys (`xx.identity`,
  `xx.as`, `xx.network`), so a clone of xx works with xxx. `git upload` takes `--message` only
  (in xx also `-m`: only `-o` has a short name). The link `git-remote-xgit` points to one program
  at a time; only `xxx git install` turns it from xx to xxx.
- `xxx account create <NAME> (--registrar <IDENTITY> | --xsystem <HOST>) [--fund] [--preview]`,
  `account link <ACCOUNT>` and `account update <ACCOUNT> --owner-key|--active-key|--memo-key
  <KEY>`, `xxx company create <NAME> --xsystem <HOST> --member <ACCOUNT=WEIGHT>… --threshold <N>`
  and `company update <ACCOUNT>`, and `xxx card read <CARD> <FILE>`, on mirrornet-xxx-cli (in xx
  `wallet create_account`, `link_identity`, `update_account_keys`, `create_company_account`,
  `update_company_account` and `read_content_card`, NX-2). Who acts is `--identity`; the founder
  of a company is the identity that acts. `account create` makes the identity in `--vault` when
  no vault has it. A `KEY` is `MBT…` or an identity's name.
- `xxx mirrorboard ci create [PATH] --identity <IDENTITY> --xsystem <HOST> [--ci-vault <VAULT>]
  [--ci-identity <NAME>] [--sync-file <PATH>] [--repo <OWNER/REPO>] [--stack <NAME>] [--preview]`
  (in xx `mirrorboard github`): the CI vault and its account through the XSystem's registrar, the
  CI identity's slot of the stack's passphrase (a new stack with a spare slot of `--identity`),
  the secrets `INFRA_VAULT` and `INFRA_RECOVERY_CODE`, the workflow, and a pull request from the
  branch `mirrorboard-ci`. The secret flags give the CI vault's local password; the vault of
  `--identity` runs already or opens at the terminal.
- `xxx stack init|deploy|configure|destroy|env <PATH>`, on xstacks-xxx-cli and the engine of
  xstacks: the object is a directory, a stack (`Pulumi.yaml`), a group (`deploy.yaml`) or a whole
  platform (`platform.yaml`), so `--all`, `--stack` and a group's name of `xstacks` are gone. The
  passphrase opens with the XKeys slot of `--identity`, its vault opened for the command only, or
  with `--slot-password-stdin|-file` (in xx `--password-*`); without either, the one XKeys slot
  whose vault is on this computer, named on standard error (several: chosen at a terminal, or
  `--identity`). `PULUMI_CONFIG_PASSPHRASE` is never read. `stack deploy --preview` is `xx stacks preview`, `stack configure --preview` is
  `configure --check`; `configure --change <KEY>` asks again for a key that is set, and
  `configure --values <FILE>` gives values from a YAML file only its owner reads, so no terminal
  is needed (a missing value in neither is still an error); `destroy`
  asks to type what goes, or `--yes`, and `destroy --unprotect` lifts the protection of
  namespaces, databases and keys first.
- `xxx stack passphrase add <IDENTITY> [PATH]`, `list` and `remove <IDENTITY>`: the XKeys slots
  of a stack's passphrase, of a platform or of a mirrorboard instance (in xx `mirrorboard
  passphrase add`); the new identity's vault opens for the command only.
- `xxx stack lock delete <STACK>` (in xstacks `unlock`): the lock a stopped run left on a stack's
  state, after its path is typed, or `--yes`.
- `xxx wallet <method>`, the methods of cli_wallet with their names, arguments and order (NX-2),
  on mirrornet-wallet-xxx-cli; `-o fields` (the default) or `-o json`. First the reads of the
  chain (`info`, `about`, `get_account_count`, `get_object`, `get_block`, `get_global_properties`,
  `get_dynamic_global_properties [--watch]`), of accounts (`get_account`, `get_account_id`,
  `get_account_name`, `get_full_account`, `list_accounts`, `list_account_balances`,
  `list_my_accounts`, `get_vesting_balances`, `get_account_storage`, `get_key_references`,
  `is_public_key_registered`), of assets, of witnesses and committee members, and of a signed
  transaction (`get_transaction_id`, `serialize_transaction`, `get_transaction_signers`);
  an account's history (`get_account_history`, `get_relative_account_history`,
  `get_account_history_by_operations`), markets (`get_order_book`, `get_limit_orders`,
  `get_account_limit_orders`, `get_call_orders`, `get_settle_orders`, `get_collateral_bids`,
  `get_market_history`), `get_htlc`, and the verifiers of signed messages (`verify_message`,
  `verify_signed_message`, `verify_encapsulated_message`),  and the 17 reads of data rooms, content cards and fee grants (`get_data_room_by_id`, …,
  `get_fee_grants_by_parent`, with `--limit` and `--start-id`).
- `xxx wallet transfer|transfer2 <FROM> <TO> <AMOUNT> <ASSET> <MEMO>`, `sign_memo`, `read_memo` and
  `sign_message`, `account_store_map`, `propose_parameter_change`, `propose_fee_change`,
  `approve_proposal`, the witness, committee and worker writes (`create_witness`, `update_witness`,
  `create_committee_member`, `withdraw_vesting`, `create_worker`, `update_worker_votes`), the votes
  (`vote_for_witness`, `vote_for_committee_member`, `set_voting_proxy`,
  `set_desired_witness_and_committee_member_count`), `htlc_create|redeem|extend`, the market
  writes (`sell_asset`, `borrow_asset`, `borrow_asset_ext`, `cancel_order`) and the 14 asset
  writes (`create_asset` … `whitelist_account`), `register_account` and `upgrade_account` (a key is
  MBT… or `<IDENTITY>[:<ROLE>]`), the ten writes of data rooms, members and card grants
  (`create_data_room` … `remove_content_card`; the vault seals the room keys) and
  `create_fee_grant|update_fee_grant|revoke_fee_grant`, and `sign_transaction`, `sign_transaction2`,
  `add_transaction_signature` (`--broadcast` also sends it), `broadcast_transaction` and
  `import_balance` (the identity's keys in place of WIF keys), `create_content_card` and
  `update_content_card` (the sealed content goes to the network's XGit; in xx also `--xgit`):
  a key argument (`get_key_references`, `is_public_key_registered`, `register_account`,
  `create_witness|update_witness`, `sign_transaction2 --signing-keys`) is MBT… or
  `<IDENTITY>[:<ROLE>]`, the identity's key of that role (active without one), described by its
  vault;
  the writes of the wallet take `--identity <IDENTITY>` (and `--vault`), the secret flags of the
  vault, which opens for the command only, and `--preview` in place of cli_wallet's
  `broadcast false`.

### Changed

- `mirrorboard deploy` signs as `--identity` only: whatever an owner signs is proposed, and the
  owner signs it with `deployment sign`, even while the owner's vault is unlocked here. The new
  `--auto-sign-with-unlocked-identities` signs as every unlocked identity and names who signed
  ("signed here as ai-payer (accounts-ai)"). `deployment sign` and `refuse` sign as `--identity`
  only; without it a terminal asks which of the identities the deployment waits for, and without
  a terminal it is `answer_needed`. `--auto-sign-with-unlocked-identities` signs as every one.
- `vault list` keeps at least 12 characters of IDENTITIES on a narrow terminal, cutting SYNC,
  PORTABLE, STATUS and LOCAL first.
- A locked vault a command opens for itself is open for that command only: its session listens in
  a directory of the command, which `vault unlock`, `vault list` and other programs do not see.
- `mirrorboard deploy` with text, with `--preview` and without, shows Pulumi's own output first,
  as Pulumi prints it (coloured on a terminal), and the signatures on the chain under it;
  `-o json` and `-o markdown` carry no output of Pulumi.
- Every list fits the terminal the same way: its lines are cut with "…" at the terminal's width,
  and `vault list` shows where a vault syncs shortly (`file <NAME>.xkeys`, `server <HOST>`); a
  framed table (`vault list -o table`, `sql query`) wraps inside its cells. In a pipe and with
  `-o json` every value stays whole.
- A locked vault and an outdated session now name `xxx vault unlock` and `xxx vault lock`.
- The room commands (`sql`, `git`, `billing`, `card read`) name an identity as xxx does,
  `ai-payer (accounts-ai)`, and ask for `--identity <IDENTITY> [--vault <VAULT>]`: they settle the
  person through xxx's own copy of person_rooms (mirrornet-xxx-cli), and xx keeps cli-runtime's.
- `--preview` reads the same in every command: "Show what would change, and change nothing"; what
  a preview of `mirrorboard deploy` shows moved to its longer help.

## [0.1.0] - 2026-11-27

The first release of xxx, the new x that replaces x and xx: its shared layer and the commands
of the program itself.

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

[Unreleased]: https://github.com/mirrorboards-cli/cli-xxx/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/mirrorboards-cli/cli-xxx/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/mirrorboards-cli/cli-xxx/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/mirrorboards-cli/cli-xxx/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/mirrorboards-cli/cli-xxx/releases/tag/v0.1.0
