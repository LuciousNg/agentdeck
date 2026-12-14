# Changelog

All notable changes to AgentDeck are recorded here. The format follows Keep a Changelog, and versions follow Semantic Versioning.

## [0.3.1] - 2026-12-14

### Added

- `agentdeck help` (and `-h`) ends with a quick reference of the common commands, and lists `usage`, `tui` and `status` first.

## [0.3.0] - 2026-12-14

### Added

- Quota for every provider, read from its own CLI:
  - Claude Code: `claude -p /usage --output-format json` (session 5h and weekly windows).
  - Codex: `codex app-server` request `account/rateLimits/read` (5h and weekly windows), falling back to the last limits in local rollout logs.
  - Gemini CLI: the `/model` "Model usage" table, read from a hidden terminal (Google sign-in only; API key and Vertex AI logins are detected and skipped).
  - Antigravity: unchanged (`agy usage --json`), now with short labels (`Gemini`, `Claude/GPT`) and windows (`5h`, `7d`).
- `agentdeck` with no command checks quota.
- `usage` prints one card per provider: bars, percentages and reset times line up across cards, plus a "Lowest" summary line. Colours when printing to a terminal.
- `usage --history` (`-H`), `-n`, and `--json`. Aliases: `agentdeck u`, `agentdeck quota`, `agentdeck st`, `agentdeck ui`; provider aliases `cc` (claude) and `agy` (antigravity).
- Providers are probed in parallel.

### Changed

- The provider is now a positional argument: `agentdeck usage claude`, `agentdeck status codex`. `--provider` still works.
- `usage` shows current quota by default; the history list moved to `usage --history`.
- TUI redesign: one-line header with tabs and a refresh spinner, Usage is the first tab, rounded panel, one-line footer. Every line is fitted to the terminal width and cut with `…`, so nothing wraps.
- Usage metrics carry `label` and `window` fields in JSON output.

### Removed

- Local file-count metrics (`local_session_files`, `local_project_files`, `local_state_files`, `settings_file`), which were not quota.

## [0.2.0] - 2026-12-14

### Changed

- `usage history` and `usage --record` are merged into `usage`. `agentdeck usage [--provider <id>] [--limit <n>]` checks quota now, records it to the local history, and shows the history as bars with the percentage left (for example `3.19% left`) and the reset time.
- `usage` shows only providers whose CLI is installed. Providers without a non-interactive quota command get one line saying where to see their quota, instead of `unsupported` entries and local file counts.
- `usage --provider <id>` says when that provider's CLI is not installed.
- JSON output of `usage` is now an object with `current` (the reports just collected) and `history` (recent snapshots).
- The TUI usage tab lists only installed providers.

### Fixed

- `agy usage --json` takes 4 to 5 seconds and often hit the 5 second command timeout, so Antigravity quota was intermittently missing. The quota command now has a 20 second timeout.

## [0.1.0] - 2026-12-14

First release for Windows (x86_64) and Ubuntu Linux (x86_64).

### Added

- `status`: detect `codex`, `claude`, `agy`, and `gemini` on `PATH`, report versions, and check authentication for Codex (`codex login status`) and Claude Code (`claude auth status`). Antigravity and Gemini CLI report authentication as unsupported.
- `account`: add, list, rename, and remove AgentDeck profiles. Aliases are validated, and references that look like API keys or tokens are rejected.
- `account env`: give each Claude Code and Codex profile its own configuration directory and print the `CLAUDE_CONFIG_DIR` or `CODEX_HOME` assignment for PowerShell, POSIX shells, or cmd.
- `account switch`: report honestly that no provider offers a native switch, with the supported workflow for each provider.
- `usage`: official quota from `agy usage --json`, local session metadata counts for the other providers, and explicit provenance (`official`, `local_session`, `estimated`, `unsupported`) for every metric. Unavailable data is never shown as zero.
- `usage --record` and `usage history`: local usage history, capped at 200 entries.
- `backup export` and `backup restore [--dry-run]`: TOML backups of configuration and account metadata. Restore keeps earlier files as `.bak`, `.bak.1`, and so on.
- `data delete [--yes]`: list, then delete, AgentDeck's own local files. Provider data and profile directories are never deleted.
- `config path|init|show|validate`, `--config`, `--verbose`, and `output_format = "json"` for machine-readable output.
- `tui`: interactive view of status, accounts, and usage with background and periodic refresh.

### Security

- AgentDeck stores no provider credentials and never reads provider credential files.
- Provider CLIs run with argument arrays, no shell, and a 5 second timeout.
- On Windows, executables are resolved only through `PATHEXT`, ignoring extensionless npm shims.
