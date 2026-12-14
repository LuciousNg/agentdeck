# Architecture

## Status

Accepted. Updated after M4 to reflect the implemented architecture.

## Product Scope

AgentDeck is a personal, local-first, terminal-only application for managing AI coding providers and account profiles.

Supported platforms:
- Windows
- Ubuntu Linux

Initial providers:
- OpenAI Codex
- Anthropic Claude Code
- Google Antigravity
- Google Gemini CLI

The application provides a CLI first and may add an interactive TUI after the core workflows are stable. It does not include a web dashboard, local HTTP API, cloud backend, project indexing, or prompt collection.

## Design Principles

- Keep the application terminal-only.
- Keep the implementation small and modular.
- Use documented provider interfaces where possible.
- Do not assume that providers expose identical capabilities.
- Keep credentials under the provider's own authentication mechanism unless a supported integration explicitly requires otherwise.
- Separate provider-specific behavior from shared account and usage models.
- Make unsupported capabilities explicit.

## Runtime Structure

```text
CLI commands
    |
Application services
    |
Provider adapters ---- Local storage
    |                       |
Provider CLIs/APIs       SQLite / TOML
    |
Operating system services
```

The CLI parses user input and calls application services. Services coordinate provider adapters and storage. Provider adapters detect installations, inspect supported authentication state, and collect usage data only from verified sources.

The TUI (`agentdeck tui`) is a second presentation layer over the same services. It does not duplicate business logic.

## Source Layout

```text
src/
├── main.rs            entry point and exit code
├── cli.rs             clap command definitions
├── error.rs           AppError
├── logging.rs         verbose stderr logger
├── commands/          one handler per top-level command
├── providers/
│   ├── mod.rs         ProviderId, status types, ProviderAdapter, inspect_all
│   ├── exec.rs        CommandRunner, PATH lookup, timeout-bounded execution
│   ├── usage.rs       usage report types and collect_usage_all
│   ├── codex.rs
│   ├── claude.rs
│   ├── antigravity.rs
│   └── gemini.rs
├── account/           AccountProfile, AccountStore, validation
├── storage/           TOML persistence for config, accounts, usage history, backups
├── system/paths.rs    platform-aware directories
└── ui/                ratatui TUI
tests/                 CLI integration tests with mock provider executables
docs/
```

Keep this structure proportional to the code. Do not create empty modules or abstractions before there is a concrete implementation need.

## Provider Adapter Boundary

Each provider adapter should expose only capabilities that have been verified for that provider.

Potential responsibilities:
- Detect whether the provider CLI or application is installed.
- Report detected version and executable path where available.
- Check authentication status using a supported mechanism.
- Manage account profiles only where the provider supports it.
- Collect usage data only from a documented or otherwise explicitly approved source.

Do not make account switching a mandatory adapter capability. Some providers may not expose a supported account-switching interface.

Implemented interface:
- `ProviderAdapter::inspect` returns a `ProviderStatus` with `InstallStatus`, `AuthStatus` (`Authenticated`, `Unauthenticated`, `Unsupported`, `Unavailable`), and `SwitchSupport`.
- Each provider module exposes `collect_usage`, returning a `ProviderUsageReport` with an `OfficialUsageState` and provenance-tagged metrics.
- All process execution goes through the `CommandRunner` trait so adapters can be tested with mocks.
- On Windows, executables are resolved only through `PATHEXT` extensions; extensionless files such as npm `sh` shims are ignored.

## Data Sources

Every usage record must identify its source category:
- Official: returned by a documented provider interface.
- LocalSession: derived from local session metadata.
- Estimated: calculated from incomplete or approximate information.
- Unsupported: the provider does not expose a usable source.

Do not combine these categories without preserving provenance. Do not present estimated usage as official quota.

## Storage

Implemented choices:
- TOML for configuration, account metadata, and usage history (see `database.md`). SQLite was not needed for the current data volume.
- OS-native credential storage is not used, because AgentDeck currently stores no secrets. It remains the only allowed option if a future feature needs one.

Do not copy provider OAuth tokens or extract credentials from provider-managed files. Prefer asking the provider CLI to perform authentication and account operations through its supported workflow.

## Platform Support

Use Rust standard path abstractions and isolate platform-specific behavior in `system/`.

Windows:
- Use platform-appropriate user data and configuration directories.
- Detect executables through PATH and supported installation locations.
- Use Windows-native credential storage only when needed.

Ubuntu:
- Follow XDG directory conventions.
- Detect executables through PATH and supported installation locations.
- Use Secret Service when available; handle unavailable or locked keyrings explicitly.

## Error Handling

Errors should identify:
- Which provider or operation failed.
- Whether the provider is missing, unsupported, unauthenticated, or temporarily unavailable.
- A safe next step for the user.

Never include secrets, tokens, prompt contents, or sensitive environment values in errors or logs.

## Decisions

Resolved:
- Account switching: no provider has a native non-interactive switch; Claude Code and Codex support isolated configuration directories (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`). See `provider-support.md`.
- Usage sources: each provider's own CLI. `agy usage --json`; `claude -p /usage --output-format json`; `codex app-server` (`account/rateLimits/read`, with rollout-log fallback); Gemini CLI's `/model` dialog read through a pseudo-terminal (`providers/pty.rs`, portable-pty + vt100). `CommandRunner` offers `run`, `converse` (stdin/stdout JSON-RPC) and `run_pty` (scripted terminal session) so all of them can be mocked in tests. Providers are probed in parallel.
- Presentation: `ui/quota_view.rs` builds the quota cards for both `agentdeck usage` and the TUI. Lines are laid out for a given width and cut with `…`; nothing wraps.
- Storage: TOML files instead of SQLite.
- TUI: included as a compact read-only view.
- Adapter interface: `ProviderAdapter` plus per-provider `collect_usage`.
- Profile isolation: Claude Code and Codex profiles map to `<data_dir>/profiles/<provider>/<alias>/`; `agentdeck account env` prints the `CLAUDE_CONFIG_DIR` or `CODEX_HOME` assignment for the user's shell. AgentDeck never launches provider CLIs interactively.

Open:
- Verifying the `agy usage --json` output schema against real output.

## Acceptance Criteria

This architecture is ready for M1 when:
- Provider-specific behavior is isolated.
- Unsupported capabilities have a defined representation.
- Credential ownership boundaries are documented.
- Windows and Ubuntu storage paths are defined.
- The first implementation milestone can be completed without implementing all providers at once.
