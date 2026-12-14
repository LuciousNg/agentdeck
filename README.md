# AgentDeck

AgentDeck is a cross-platform terminal tool for managing AI coding providers and their accounts.

It provides a unified interface for inspecting provider status, managing account profiles, and monitoring usage where supported.

## Supported Platforms

- Windows
- Ubuntu Linux

## Supported Providers

- OpenAI Codex
- Anthropic Claude Code
- Google Antigravity
- Google Gemini CLI

Provider capabilities depend on officially supported interfaces and locally available data.

## Features

- **Quota at a glance**: `agentdeck` (no arguments) asks every installed provider CLI for its remaining quota and prints one card per provider, with bars, percentages and reset times aligned across cards.
- **Straight from each CLI**: AgentDeck runs the provider's own command (or slash command) and reads the answer. It never calls private HTTP APIs and never reads provider credentials.
- **Compact TUI** (`agentdeck tui`): the same cards, refreshed in the background, sized to the terminal so that no line ever wraps; long text is cut with `…`.
- Detect installed provider CLIs (`codex`, `claude`, `agy`, `gemini`) and their versions, and check authentication where the provider offers a non-interactive command (Codex, Claude Code).
- Manage AgentDeck account profiles and aliases (add, list, rename, remove), with isolated configuration directories for Claude Code and Codex (`agentdeck account env`).
- Local quota history (last 200 entries) with `agentdeck usage --history`.
- Export and restore AgentDeck configuration and account metadata (never provider credentials or usage history).
- Delete all AgentDeck local files with `agentdeck data delete` (lists files first; `--yes` deletes).

### How quota is read

| Provider | What AgentDeck runs | Shows |
|---|---|---|
| Claude Code | `claude -p /usage --output-format json` (runs the slash command locally, no model call) | Session 5h, weekly (all models, per model) |
| Codex | `codex app-server`, request `account/rateLimits/read` (the data behind `/status`) | 5h and weekly windows |
| Antigravity | `agy usage --json` | Every quota bucket (Gemini, Claude/GPT, enterprise pools) |
| Gemini CLI | starts `gemini` in a hidden terminal, types `/model` and reads its "Model usage" table | Per-model quota |

Notes:

- Codex: if `app-server` fails, AgentDeck falls back to the last limits Codex logged in `$CODEX_HOME/sessions/**/rollout-*.jsonl`, shown dimmed and marked `local log`.
- Gemini CLI shows quota only when signed in with Google. With an API key or Vertex AI (`security.auth.selectedType` in `~/.gemini/settings.json`), AgentDeck says so without starting `gemini`. A signed-in check takes about 7 to 10 seconds.
- Claude Code and Codex report quota only for subscription logins, not API keys.

Example:

```text
● Claude Code  v2.1.346 · claude.ai                                         /usage
  Session    5h ███████████████████████░░░░░░░  76%  ↻ Dec 14, 5:30pm
  All models 7d ████████████████░░░░░░░░░░░░░░  53%  ↻ Dec 19, 8pm

● Antigravity  v1.5.30                                                    agy usage
  Gemini     7d █░░░░░░░░░░░░░░░░░░░░░░░░░░░░░   3%  ↻ in 2d 2h

● Gemini CLI  v0.73.0                                                      no quota
  – Gemini CLI shows quota only when signed in with Google; this login uses an API key

Lowest  3%  Antigravity · Gemini 7d
```

Bars are green above 50% left, yellow from 20%, red below 20%.

See `docs/provider-support.md` for the per-provider capability matrix.

## Installation

Latest release: **v0.3.1**. Linux (Ubuntu 22.04+, x86_64):

```bash
v=v0.3.1; f=agentdeck-$v-x86_64-unknown-linux-gnu
curl -LO https://github.com/LuciousNg/agentdeck/releases/download/$v/$f.tar.gz
curl -LO https://github.com/LuciousNg/agentdeck/releases/download/$v/$f.tar.gz.sha256
sha256sum -c $f.tar.gz.sha256 && tar xzf $f.tar.gz
install -m 755 $f/agentdeck ~/.local/bin/agentdeck
```

From source: `cargo install --git https://github.com/LuciousNg/agentdeck --tag v0.3.1 --locked`.

See `docs/install.md` for Windows, building from source, and uninstalling.

## Usage

```bash
agentdeck                          # check quota for every installed provider
agentdeck usage claude             # one provider: codex | claude (cc) | antigravity (agy) | gemini
agentdeck u agy                    # short alias (also: agentdeck quota)
agentdeck usage --history -n 10    # recorded history, last 10 entries
agentdeck usage --json             # machine-readable output
agentdeck tui                      # interactive view (alias: agentdeck ui)
agentdeck status [provider]        # install + auth status (alias: st)
agentdeck help                     # every command with a quick reference (also: -h)
```

Every `usage` run records the result to the local history.

TUI keys: `1`/`2`/`3` or `←`/`→` (`h`/`l`, `Tab`) switch between Usage, Status and Accounts; `↑`/`↓` (`j`/`k`, `PgUp`/`PgDn`, `g`) scroll; `r` refreshes now; `q` or `Esc` quits. Data refreshes automatically every `refresh_interval_secs` (default 60).

Other commands:

```bash
agentdeck account list [--provider <id>]
agentdeck account add <provider> <alias> [--label <text>] [--reference <id>]
agentdeck account rename <provider> <old-alias> <new-alias>
agentdeck account remove <provider> <alias>
agentdeck account env <provider> <alias> [--shell <powershell|posix|cmd>]
agentdeck account switch <provider> <alias>
agentdeck backup export <path>
agentdeck backup restore <path> [--dry-run]
agentdeck config <path|init|show|validate>
agentdeck data delete [--yes]
```

Global options: `--config <path>` to use a specific configuration file, `-v/--verbose` for diagnostics on stderr.

Set `output_format = "json"` in the configuration file to make every command print JSON. Colours are off when output is piped or `NO_COLOR` is set.

## Using Separate Accounts

Claude Code and Codex read their configuration directory from `CLAUDE_CONFIG_DIR` and `CODEX_HOME`. AgentDeck gives each profile its own directory under `<data_dir>/profiles/<provider>/<alias>/` and prints the assignment for your shell:

```powershell
agentdeck account add claude work
agentdeck account env claude work | Invoke-Expression
claude auth login
```

```bash
eval "$(agentdeck account env claude work --shell posix)"
claude auth login
```

The setting lasts for the current shell session only. The provider CLI writes its own login data into the profile directory; AgentDeck never reads it. Renaming a profile moves the directory; removing a profile keeps it so the login is not discarded by accident.

## Data Locations

| File | Windows | Ubuntu |
|---|---|---|
| `config.toml` | `%APPDATA%\agentdeck\` | `$XDG_CONFIG_HOME/agentdeck/` or `~/.config/agentdeck/` |
| `accounts.toml`, `usage_history.toml` | `%LOCALAPPDATA%\agentdeck\` | `$XDG_DATA_HOME/agentdeck/` or `~/.local/share/agentdeck/` |

Run `agentdeck config path` to print the resolved paths. AgentDeck never stores provider OAuth tokens or API keys.

## Technology Stack

- Rust (edition 2024)
- clap
- ratatui and crossterm
- portable-pty and vt100 (hidden terminal for Gemini CLI's `/model`)
- serde, TOML, and JSON
- TOML files for configuration and metadata (SQLite is not used; see `docs/database.md`)

## Development

Requirements:

- Rust toolchain (stable) and Cargo
- Windows: Visual Studio Build Tools with the C++ workload (MSVC linker)

Build, run and test:
```bash
cargo build
cargo run
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

## Project Structure

```text
src/
├── commands/
├── providers/
├── account/
├── storage/
├── system/
└── ui/

tests/
docs/
```

## Design Principles

- Terminal-only interface.
- Local-first architecture.
- Cross-platform support.
- Provider-specific integrations.
- Secure credential handling.
- No prompt or source-code collection by default.
- No dependency on undocumented private APIs.
- No automated quota-limit evasion.

## Project Status

Current version: 0.3.1. Milestones M0 to M4 are complete; M5 (testing and release) is in progress. See `docs/roadmap.md`. Features and provider integrations are subject to change.

## License

AgentDeck is released under the MIT License. See `LICENSE`.
