# heliosctl

The Helios Control API's command-line client, for operators and AI agents (HLD 7.3.4 and
7.3.4.1 in the Notion page "Helios - High-Level Design"). The Control API lives in
[helios-cloud](https://github.com/kench/helios-cloud) under `/v1/control`; its model is
[helios-contract](https://github.com/kench/helios-contract), a git submodule here.

```sh
heliosctl devices list
heliosctl --json devices get t-01M80KAX049HNYQ4K9NYP8SNFH
heliosctl devices reboot t-01M80KAX… --yes          # refuses while a stream is live
heliosctl devices power-off t-01M80KAX… --yes --force # stays off until turned on by hand
heliosctl schema SetWifiNetwork

heliosctl streams list t-01M80KAX049HNYQ4K9NYP8SNFH
heliosctl streams start t-01M80KAX049HNYQ4K9NYP8SNFH pocket --wait
heliosctl streams update t-01M80KAX… pocket --bitrate 3000 --dry-run
heliosctl streams update t-01M80KAX… pocket --source rtmp:ingest --encoding-profile hevc
heliosctl streams set-destination t-01M80KAX… pocket --url 'srtla://10.0.0.1:5000'
heliosctl streams set-destination t-01M80KAX… pocket --url-file - < destination.txt
heliosctl streams sessions t-01M80KAX… pocket        # each live run's metrics summary, 28 days
heliosctl streams metrics t-01M80KAX… pocket --windows --step 1m

heliosctl inputs list t-01M80KAX…
heliosctl profiles list t-01M80KAX…
heliosctl location t-01M80KAX…        # the GPS fix: the device's exact position
heliosctl locations t-01M80KAX… --limit 20   # where it's been, newest first (30 days)
heliosctl uplinks t-01M80KAX…         # interfaces, shared connections, bonded or standby
heliosctl wifi list t-01M80KAX…
heliosctl wifi set t-01M80KAX… --ssid 'Venue Media' --passphrase-file - < passphrase.txt
heliosctl wifi set t-01M80KAX… --ssid 'Guest' --open
heliosctl wifi remove t-01M80KAX… --ssid 'Guest'
```

Sources: `camera:<video>[,audio=<device>]` (`usb:1-1.3` or `<vid>:<pid>:<serial>`),
`rtmp:<key>` (`ingest`, `ingest-<n>`), `test[:<WxH>][@<fps>]`. Bitrates: kbit/s, or `default`.
`--profile` is always the AWS profile; a stream's profile is `--encoding-profile`.

## For agents

- `--json` on every command prints exactly one JSON document on stdout: the API's response,
  with the model's member names. Errors then go to stderr as
  `{"error": {"type", "message", ...the error's members}}`.
- Never interactive: no prompts, no pager, no browser. `devices reboot` and `devices power-off`
  need `--yes` instead of asking, and are never retried (a timed-out one may have gone through).
- Changes (`streams start|stop|update|set-destination`) carry a client token (`--client-token`,
  default random), so they're retried safely. `--dry-run` checks the input with the service's
  rules and prints `{"dryRun": true, "request": {...}}` without sending; for a device ID it needs
  no credentials. A device on Helios 0.16.0 or later applies a change before the API answers, or
  refuses it whole (`StreamChangeRefused`, 4, every refused setting listed); an older one applies
  it later. `--wait [--timeout 60]` then polls until the stream is `live` (desired live) or
  `stopped` (0), and fails if it fails (1), a setting is refused (4) or the time runs out (5).
- A Wi-Fi passphrase only comes from `--passphrase-file` (or `-` for stdin), never an argument.
  `wifi set` needs `--passphrase-file` or `--open`.
- A destination with an SRT passphrase is read from `--url-file` (or `-` for stdin), never the
  command line.
- Secrets are printed as `***`: SRT passphrases (`passphrase=***`) and Wi-Fi passphrases, which
  the Control API keeps for operators. `--show-secrets` prints them in full.
- `heliosctl schema [operation]` prints the API's OpenAPI description (the contract's release
  file, `schema/HeliosControl.openapi.json`, checked in tests against the pinned model).
- Exit codes:

| Code | Meaning |
| --- | --- |
| 0 | Done |
| 1 | Anything else: a network error, an internal error, a bad response |
| 2 | Invalid input: usage, `ValidationException`, `InvalidDestination` |
| 3 | Not found: `DeviceNotFound`, `StreamNotFound`, `StreamSessionNotFound` |
| 4 | Refused: `SettingUnavailable`, `StreamChangeRefused`, `WifiNetworkRefused`, `DevicePowerRefused`, the device's `rejected` |
| 5 | The device didn't answer or reach the state in time: `DeviceUnreachable`, `--wait` timing out |
| 6 | Not authorized: no credentials, HTTP 403 |
| 7 | The device hasn't reported that: `DeviceStateUnavailable` |
| 8 | Throttled: `RateLimited`, after retries |

## Install

Prebuilt binaries are on each [release](https://github.com/kench/helios-cli/releases): Linux
x86_64 and arm64 (glibc 2.31 or newer: Debian 11, Ubuntu 22.04) and macOS on Apple silicon:

```sh
version=0.9.0 target=x86_64-unknown-linux-gnu    # or aarch64-unknown-linux-gnu, aarch64-apple-darwin
base=https://github.com/kench/helios-cli/releases/download/v$version
curl -fLO "$base/heliosctl-$version-$target.tar.gz" -fLO "$base/SHA256SUMS"
sha256sum --ignore-missing -c SHA256SUMS          # macOS: shasum -a 256 --ignore-missing -c SHA256SUMS
tar -xzf "heliosctl-$version-$target.tar.gz"
install -m 0755 "heliosctl-$version-$target/heliosctl" ~/.local/bin/
mkdir -p ~/.local/share/man/man1 && cp "heliosctl-$version-$target"/man/*.1 ~/.local/share/man/man1/
```

Or build it: `cargo install --locked --git https://github.com/kench/helios-cli.git`.

A release is a `v<version>` tag on `main` matching `Cargo.toml`; `.github/workflows/release.yml`
checks that, builds, and publishes. The PR that bumps the version also regenerates the SBOM
(`sbom.cdx.json`, with `.github/scripts/sbom.sh`).

## Setup

**Endpoint** (not a secret): `--endpoint`, `HELIOS_CONTROL_URL`, or
`~/.config/heliosctl/config.toml`:

```toml
endpoint = "https://<api-id>.execute-api.us-west-2.amazonaws.com/dev"
profile = "helios-operator"   # the default
region = "us-west-2"          # else the profile's
```

**Credentials**: the AWS credential chain (`--profile`, `AWS_PROFILE`, default
`helios-operator`). heliosctl stores no secret. The profile should assume the role, so calls use
short-lived sessions:

```ini
# ~/.aws/config
[profile helios-operator]
role_arn = arn:aws:iam::<account>:role/helios-operator
source_profile = default
region = us-west-2
```

With `aws login` (a `login_session` profile), which the Rust AWS SDK can't read yet, bridge it
through the AWS CLI:

```ini
[profile helios-login]
credential_process = aws configure export-credentials --profile default --format process

[profile helios-operator]
role_arn = arn:aws:iam::<account>:role/helios-operator
source_profile = helios-login
region = us-west-2
```

## Agent skill

`skills/heliosctl/` is an [Agent Skills](https://agentskills.io/specification) skill (`SKILL.md`
with `name` and `description`, plus `references/`), the format both Claude and ChatGPT/Codex
read. It teaches an agent to run heliosctl safely: always `--json`, read before changing,
`--dry-run` first, client tokens and `--wait` for stream changes, ask before anything that takes a
stream off air or a device off its network, and never put a passphrase in an argument. Each
release has it as `heliosctl-skill.zip`, and in every tarball under `skills/`.

- **Claude Code**: copy `skills/heliosctl` to `~/.claude/skills/heliosctl` (or a project's
  `.claude/skills/`), where heliosctl and the AWS credentials are.
- **Claude on the web**: the skill uploads (`heliosctl-skill.zip`), but claude.ai runs skills in its
  sandbox, which has no heliosctl, no AWS credentials and limited network access. That needs the
  Control API's MCP connector (board task "Control API MCP connector for Claude on the web"); the
  skill will then use its tools.
- **ChatGPT / Codex**: the same folder; install it as their skills documentation describes.

`tests/skill.rs` checks the format, the links, and that every command and flag the skill names
exists and parses, so a change to the CLI that breaks the skill fails CI.

## Manual pages

`man/` holds `heliosctl(1)` and a page per subcommand (`heliosctl-streams-start(1)`, ...), generated
from the command line's own definitions: `man -l man/heliosctl.1`, or put `man/` on your
`MANPATH`. After changing a command, flag or help text, run `cargo run --example manpages`; a test
fails until the pages match.

## Development

```sh
git submodule update --init
cargo +nightly fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo llvm-cov --locked --workspace --fail-under-lines 90
```

The toolchain is pinned in `rust-toolchain.toml`; rustfmt runs on nightly. Conventional Commits
for commits and PR titles, squash merges. License: CC0-1.0.
