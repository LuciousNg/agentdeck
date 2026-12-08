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

Planned features:

- Detect installed AI coding tools.
- Inspect provider authentication status.
- Manage account profiles and aliases.
- Switch accounts through supported provider mechanisms.
- Monitor usage and quota where reliable data is available.
- Back up and restore AgentDeck configuration.
- Provide an interactive terminal interface.

## Technology Stack

- Rust
- clap
- ratatui
- SQLite
- TOML
- OS-native keyring

## Development

Requirements:

- Rust toolchain
- Cargo

Build:

```bash
cargo build
```

Run:

```bash
cargo run
```

Run tests:

```bash
cargo test
```

Check formatting:

```bash
cargo fmt --check
```

Run linter:

```bash
cargo clippy -- -D warnings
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

AgentDeck is under active development. Features and provider integrations are subject to change.

## License

To be determined.
