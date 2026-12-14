# Security and Privacy

## Status

Accepted. This document defines the security baseline for AgentDeck. AgentDeck currently stores no secrets and does not use the OS keyring.

## Security Goals

- Do not expose provider credentials.
- Do not interfere with provider-managed authentication.
- Do not collect prompts, responses, or source-code contents by default.
- Keep application data local.
- Avoid unsafe command execution.
- Make sensitive operations understandable to the user.

## Credential Handling

- Do not extract, decode, copy, or reuse OAuth tokens from provider-managed files.
- Do not store provider OAuth tokens in SQLite, TOML, JSON, source code, or logs.
- Prefer provider-supported login and account-management commands.
- Use the OS keyring only for secrets explicitly provided to AgentDeck and required by a supported feature.
- If the keyring is unavailable or locked, fail safely. Do not silently fall back to plaintext storage.
- Never include credentials in error messages or diagnostic output.

## Local Data

AgentDeck should store only the metadata needed for its features.

Do not collect by default:
- Prompts or model responses.
- Source-code contents.
- Full conversation transcripts.
- Environment variables unrelated to AgentDeck.
- Provider credential files.

Local paths, account labels, and usage history can still be sensitive. Keep data in the current user's application data directory and document backup contents.

## Process Execution

When invoking provider CLIs:
- Use process APIs with argument arrays rather than constructing shell command strings.
- Do not pass secrets through command-line arguments.
- Validate paths and user-supplied values.
- Apply timeouts to commands that may hang.
- Capture only the output needed for the requested operation.
- Redact sensitive output before logging.

Do not provide a general-purpose shell execution feature through AgentDeck.

## Provider Interfaces

- Prefer documented commands and supported APIs.
- Do not depend on undocumented private endpoints for core functionality.
- Do not bypass provider authentication, access controls, quotas, or usage limits.
- Do not automate account rotation to evade usage limits.
- If a capability is not supported, report it as unsupported and direct the user to the provider's official workflow.

## File Permissions

Use operating-system defaults for private user data directories and tighten permissions where supported.

Do not create world-readable files containing account metadata or secrets.

## Backup and Export

- Exclude credentials and provider-managed authentication data.
- Warn users that account labels, local paths, and usage history may be sensitive.
- Validate imported files.
- Do not execute content from backup files.
- Avoid overwriting provider configuration.

## Logging

Logs must not contain:
- Access tokens or API keys.
- Passwords.
- Authorization headers.
- Prompt or response contents.
- Full environment dumps.

Prefer structured, minimal diagnostic events.

## Threat Model

Assets:
- Provider account access.
- AgentDeck account metadata.
- Local usage history.
- Local project paths.
- User configuration.

Potential threats:
- Accidental secret disclosure through logs or backups.
- Malicious or malformed imported data.
- Unsafe process argument handling.
- Untrusted local process interacting with AgentDeck data.
- Incorrect assumptions about provider account-switching behavior.

Mitigations:
- Keep credential ownership with the provider.
- Validate imports and configuration.
- Avoid arbitrary shell execution.
- Bind no network service in the initial terminal-only design.
- Clearly label unsupported and estimated provider data.
- Review dependencies and permissions.

## Acceptance Criteria

Security requirements are met when:
- No provider OAuth tokens are stored by AgentDeck.
- Logs and backups exclude secrets.
- Provider operations use supported mechanisms.
- Imported data is validated.
- No network listener is required by the initial application.
