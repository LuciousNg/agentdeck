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

- Detect installed provider CLIs (`codex`, `claude`, `agy`, `gemini`) and their versions.
- Check authentication status where the provider offers a non-interactive command (Codex, Claude Code).
- Manage AgentDeck account profiles and aliases (add, list, rename, remove).
- Isolated profiles for Claude Code and Codex: each profile gets its own configuration directory, and `agentdeck account env` prints the documented `CLAUDE_CONFIG_DIR` or `CODEX_HOME` assignment for the current shell.
- Report account switching honestly: no provider offers a native non-interactive switch, so AgentDeck shows the provider's supported workflow instead.
- Collect usage data with explicit provenance (`official`, `local_session`, `estimated`, `unsupported`); official quota is currently available only through `agy usage --json`. For the other providers, `usage` says where to see quota inside their interactive session.
- `agentdeck usage` checks quota, records it to a local history (last 200 entries), and shows the remaining percentage as a bar for each installed provider.
- Export and restore AgentDeck configuration and account metadata (never provider credentials or usage history).
- Delete all AgentDeck local files with `agentdeck data delete` (lists files first; `--yes` deletes).
- Compact interactive TUI (`agentdeck tui`) over the same services as the CLI.

See `docs/provider-support.md` for the per-provider capability matrix.

## Installation

See `docs/install.md` for release archives, building from source, and uninstalling.

## Usage

```bash
agentdeck status [--provider <codex|claude|antigravity|gemini>]
agentdeck usage [--provider <id>] [--limit <n>]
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
agentdeck tui
```

Global options: `--config <path>` to use a specific configuration file, `-v/--verbose` for diagnostics on stderr.

Set `output_format = "json"` in the configuration file for machine-readable output.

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

Milestones M0 to M4 are complete; M5 (testing and release) is in progress. See `docs/roadmap.md`. Features and provider integrations are subject to change.

## License

AgentDeck is released under the MIT License. See `LICENSE`.
