# Provider Support Matrix

## Status

M0 research completed on 2026-12-09 based on official documentation and public repositories. Entries marked `Not verified` or `Unsupported` must not be treated as implemented or supported.

## Providers in Scope

- OpenAI Codex
- Anthropic Claude Code
- Google Antigravity
- Google Gemini CLI

## Capability Definitions

- Detect installation: determine whether the CLI or application is installed.
- Check authentication: inspect sign-in state through a supported mechanism.
- Switch account: change the active account through a supported mechanism.
- Usage: collect usage data from an official or documented source.
- Local session data: read documented local metadata without collecting conversation content.

## Initial Matrix

| Capability | Codex | Claude Code | Antigravity | Gemini CLI |
|---|---|---|---|---|
| Detect installation | Verified | Verified | Verified | Verified |
| Check authentication | Verified | Verified | Unsupported | Unsupported |
| Switch account | Partially verified | Partially verified | Unsupported | Unsupported |
| Official usage or quota | Partially verified | Verified | Verified | Partially verified |
| Local session metadata | Verified | Verified | Verified | Verified |

Do not mark a capability as supported until the exact command, API, or documented data source has been verified.

## Research Records

### OpenAI Codex

- Official documentation: `https://developers.openai.com` / `https://github.com/openai/codex`
- CLI installation detection: `codex` executable on `PATH`; `codex --version` and `codex doctor`.
- Authentication status command or interface: `codex login status` (exits `0` when a valid session exists and prints the active sign-in mode: ChatGPT account or API key). Also supports `codex login`, `codex login --device-auth`, `codex login --with-api-key`, `codex login --with-access-token`, and `codex logout`.
- Account switching support: Partially verified. No native switch command; switching requires `codex logout` followed by `codex login`, or isolating environments via the `CODEX_HOME` environment variable. AgentDeck uses `CODEX_HOME` per profile (`agentdeck account env codex <alias>`). When `cli_auth_credentials_store` uses the OS credential store, isolation of credentials between profiles has not been verified.
- Usage or quota source: Partially verified. Interactive `/status` shows the 5-hour and weekly windows. AgentDeck reads the same data from `codex app-server` (line-delimited JSON-RPC without the `jsonrpc` field): `initialize`, `initialized`, then `account/rateLimits/read`, whose result holds `rateLimits.primary` / `rateLimits.secondary` with `usedPercent`, `windowDurationMins` and `resetsAt` (Unix seconds). Fallback: the last `rate_limits` event (`used_percent`, `window_minutes`, `resets_at`) in `$CODEX_HOME/sessions/**/rollout-*.jsonl`, labelled `local_session`. Not yet run against a real `codex` install on an AgentDeck development machine (2026-12-14); covered by unit tests with recorded shapes only.
- Local metadata location, if documented: `$CODEX_HOME` (defaults to `~/.codex/`), including `config.toml` and `sessions/` rollout logs. (`auth.json` also resides here when file-based credential storage is used; AgentDeck must not read or copy it.)
- Platform differences: Uses `~/.codex` (or `%USERPROFILE%\.codex` on Windows) unless `CODEX_HOME` is set; credential storage can use `auth.json` or the OS credential store via `cli_auth_credentials_store`.
- Terms or policy constraints: ChatGPT subscription login is governed by ChatGPT plan limits; API key login is billed to the OpenAI developer organization. No automated quota evasion.
- Known limitations: `codex login` may clear existing `auth.json` before completing a new login flow, so failed logins can log out the active session.
- Research date: 2026-12-09
- Verification status: Verified for installation, auth status, and local paths; Partially verified for switching through `CODEX_HOME` isolation.

### Anthropic Claude Code

- Official documentation: `https://code.claude.com`
- CLI installation detection: `claude` executable on `PATH`; `claude --version`.
- Authentication status command or interface: `claude auth status` (outputs JSON by default, or human-readable with `--text`; exits `0` when logged in and `1` when not; includes `loginExpiresAt` in v2.1.318+). Also supports `claude auth login` (`--email`, `--sso`, `--console`), `claude auth logout`, and `ANTHROPIC_API_KEY` environment variable.
- Account switching support: Partially verified. No native `switch` subcommand exists, but `CLAUDE_CONFIG_DIR` is supported to isolate separate account configurations cleanly alongside `claude auth login` / `claude auth logout`.
- Usage or quota source: Verified (subscription logins). `claude -p /usage --output-format json --no-session-persistence` runs the `/usage` slash command locally (`num_turns: 0`, `local_command: "usage"`, no model call) and returns its text in `result`, e.g. `Current session: 44% used · 4h 41m of 5h · resets Dec 14, 12:30pm (Asia/Ho_Chi_Minh)` and `Current week (all models): 45% used · …`. Reset times are local wall-clock text, kept as is. AgentDeck rejects a result with `num_turns > 0` (an older CLI that sent `/usage` to the model). Verified with Claude Code 2.1.346 on 2026-12-14.
- Local metadata location, if documented: Configuration directory defaults to `~/.claude/` on Linux and `%USERPROFILE%\.claude\` on Windows (overridable via `CLAUDE_CONFIG_DIR`). Session/project metadata is stored under `~/.claude/projects/` (or `$CLAUDE_CONFIG_DIR/projects/`). AgentDeck must not read or copy `.credentials.json`.
- Platform differences: The configuration directory is under the user's home directory on both platforms (`~/.claude/` on Linux, `%USERPROFILE%\.claude\` on Windows).
- Terms or policy constraints: Subscription logins (`claude.ai`) are bound by consumer/Team plan limits; Console/API key logins are bound by organization API rate limits and workspace spending limits.
- Known limitations: Active background sessions retain the OAuth token initialized at startup until restarted.
- Research date: 2026-12-09
- Verification status: Verified for installation, `claude auth status`, and `CLAUDE_CONFIG_DIR`; Partially verified for switching and usage.

### Google Antigravity

- Official documentation: `https://antigravity.google`
- CLI installation detection: `agy` executable on `PATH`; `agy --version`. Installed via `https://antigravity.google/cli/install.ps1` (Windows) or `https://antigravity.google/cli/install.sh` (Linux/macOS).
- Authentication status command or interface: Unsupported as a dedicated non-interactive `auth status` subcommand. Launching `agy` without an active session triggers Google OAuth (or remote SSH code flow). `GEMINI_API_KEY` is supported for headless API key mode. Signing out uses interactive `/logout`.
- Account switching support: Unsupported. Requires `/logout` and re-authenticating on next launch.
- Usage or quota source: Verified (for Google OAuth logins). `agy usage` and `agy usage --json` (v1.5.22+) return remaining model quotas and reset timers non-interactively from the shell. Also available interactively via `/usage` or `/quota`. Unavailable when using `GEMINI_API_KEY`.
- Local metadata location, if documented: `~/.gemini/antigravity-cli/settings.json` (User/workspace settings). OAuth credentials are stored in the OS-native keyring (Windows Credential Manager, Linux `libsecret`/Secret Service); AgentDeck must not read provider keyring entries.
- Platform differences: Uses Windows Credential Manager on Windows and Secret Service (`libsecret`) on Linux.
- Terms or policy constraints: Subject to Google account tier (Free, Plus, Pro, Ultra) or Google Cloud / Vertex AI enterprise workspace policies.
- Known limitations: `agy usage --json` is only available for Google Account OAuth logins, not `GEMINI_API_KEY` mode. No dedicated non-interactive `agy auth status` command.
- Output schema of `agy usage --json` (agy 1.5.22 to 1.5.30): one JSON document with `status` (`"SUCCESS"` on success) and `command.data.groups[]`, each group having `name` and `buckets[]`. A bucket has `id` and `remaining_fraction` (0 to 1), and optionally `name`, `window` (`"weekly"` or `"5h"`), and `reset_time` (ISO 8601 UTC; `1970-01-01T00:00:00Z` means no pending reset). Consumer accounts report the groups "Gemini Models" and "Claude and GPT models"; Gemini Enterprise reports one "All Models" group whose buckets have no `window`. Some accounts print "no quota summary is available for this account" instead of quota data.
- Schema evidence: raw and trimmed output published in public issue trackers of other agy integrations (for example `getpaseo/paseo#12329` and `ersinkoc/phonebox#1683`). It has not yet been captured from an agy installation on an AgentDeck development machine, and the exit code of the no-quota case is unknown. AgentDeck reports any unrecognized output as `unavailable`, never as zero.
- Research date: 2026-12-09
- Verification status: Verified for installation and `agy usage --json`; Unsupported for non-interactive auth status and account switch.

### Google Gemini CLI

- Official documentation: `https://geminicli.com` / `https://github.com/google-gemini/gemini-cli`
- CLI installation detection: `gemini` executable on `PATH`; `gemini --version` (installed via `npm install -g @google/gemini-cli`).
- Authentication status command or interface: Unsupported as a dedicated non-interactive CLI subcommand. Authentication is configured interactively on first launch or via `/auth` inside a session (Sign in with Google OAuth), or via `GEMINI_API_KEY` / Vertex AI (`GOOGLE_API_KEY`, `GOOGLE_GENAI_USE_VERTEXAI`, `GOOGLE_CLOUD_PROJECT`) environment variables.
- Account switching support: Unsupported natively. Interactive `/auth` allows changing auth method or re-authenticating.
- Usage or quota source: Partially verified. Headless `gemini -p "/stats"` sends the text to the model (it costs quota), so it is not used. Quota is drawn only in the interactive UI: the `/model` dialog shows a "Model usage" table (`name  ▬▬▬▬  NN%  reset`, NN = percent used) for Google sign-in. AgentDeck starts `gemini --skip-trust` in a pseudo-terminal inside an empty temp directory, waits for the prompt, types `/model`, reads the screen, and stops the process. API key and Vertex AI logins (`security.auth.selectedType` in `~/.gemini/settings.json`) are reported as unsupported without starting `gemini`. Verified with Gemini CLI 0.73.0 on 2026-12-14 that the dialog opens and is read; the quota table itself was checked only against the CLI source, because the test machine uses an API key.
- Local metadata location, if documented: `~/.gemini/` stores local configuration and session state. (OAuth credential files such as `oauth_creds.json` also reside here; AgentDeck must not read or copy them.)
- Platform differences: Requires `GOOGLE_CLOUD_PROJECT` for Google Workspace, enterprise, or Gemini Code Assist accounts on all platforms.
- Terms or policy constraints: Free, Google AI Pro/Ultra, and Code Assist/Vertex AI tiers enforce daily request quotas and project policies.
- Known limitations: No official non-interactive CLI subcommands for auth status, account listing, switching, or quota retrieval.
- Research date: 2026-12-09
- Verification status: Verified for installation and local paths; Unsupported for non-interactive auth status and account switch.

## Evidence Rules

- Prefer official provider documentation.
- Record the exact documentation page or command used.
- Distinguish documented interfaces from observed but undocumented behavior.
- Do not infer account switching from the existence of multiple local credential files.
- Do not infer official quota from local token counts.
- Record platform-specific differences.

## Capability Status Values

Use one of:
- `Verified`: confirmed by current official documentation or a reproducible supported interface.
- `Partially verified`: only some platforms or account types are supported.
- `Not verified`: research is incomplete.
- `Unsupported`: no supported mechanism was found.
- `Deferred`: intentionally excluded from the current release.

## Product Rule

AgentDeck must remain useful even when a provider exposes only installation detection and authentication status. Unsupported usage or account operations must be shown honestly rather than simulated.
