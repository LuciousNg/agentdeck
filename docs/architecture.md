# Architecture

## Status

Draft for M0. This document records the proposed architecture, not completed implementation.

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

## Proposed Runtime Structure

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

A TUI can be added later as another presentation layer over the same application services. It must not duplicate business logic.

## Proposed Source Layout

```text
src/
├── main.rs
├── cli/
├── commands/
├── providers/
│   ├── codex.rs
│   ├── claude.rs
│   ├── antigravity.rs
│   └── gemini.rs
├── account/
├── storage/
├── system/
└── ui/
tests/
docs/
```

Keep this structure proportional to the code. Do not create empty modules or abstractions before there is a concrete implementation need.

## Provider Adapter Boundary

Each provider adapter should expose only capabilities that have been verified for that provider.

Potential responsibilities:
- Detect whether the provider CLI or application is installed.
- Report detected version and executable path where available.
- Check authentication status using a supported mechanism.
- List or manage account profiles only where the provider supports it.
- Collect usage data only from a documented or otherwise explicitly approved source.

Do not make account switching a mandatory adapter capability. Some providers may not expose a supported account-switching interface.

A future interface may use capability results rather than assuming every provider implements every operation. Exact Rust traits should be finalized after provider research.

## Data Sources

Every usage record must identify its source category:
- Official: returned by a documented provider interface.
- LocalSession: derived from local session metadata.
- Estimated: calculated from incomplete or approximate information.
- Unsupported: the provider does not expose a usable source.

Do not combine these categories without preserving provenance. Do not present estimated usage as official quota.

## Storage

Proposed choices:
- SQLite for structured AgentDeck metadata and usage snapshots.
- TOML for non-secret application configuration.
- OS-native credential storage only when AgentDeck has a legitimate need to store a user-provided secret.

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

## Decisions Deferred

The following remain open until research is complete:
- Exact account switching support per provider.
- Exact usage and quota sources per provider.
- Whether SQLite is needed in the first MVP or a simpler file store is sufficient.
- Whether TUI belongs in the first release.
- Exact provider adapter trait signatures.

## Acceptance Criteria

This architecture is ready for M1 when:
- Provider-specific behavior is isolated.
- Unsupported capabilities have a defined representation.
- Credential ownership boundaries are documented.
- Windows and Ubuntu storage paths are defined.
- The first implementation milestone can be completed without implementing all providers at once.
