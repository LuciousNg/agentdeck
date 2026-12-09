# AgentDeck Development Guidelines

## Project Overview

AgentDeck is a personal, cross-platform terminal application for managing AI coding providers and accounts.

Supported platforms:
- Windows
- Ubuntu Linux

Supported providers:
- OpenAI Codex
- Anthropic Claude Code
- Google Antigravity (Tryin)
- Google Gemini CLI

## Core Principles

- Keep the application terminal-only.
- Prefer simple and maintainable solutions.
- Follow the existing project structure.
- Avoid unnecessary dependencies and abstractions.
- Keep provider integrations independent.
- Use documented and supported provider interfaces.
- Do not assume unsupported provider capabilities.

## Code Style

- Use idiomatic Rust.
- Follow `rustfmt`.
- Use meaningful and consistent names.
- Keep functions focused and reasonably small.
- Avoid unnecessary comments.
- Keep comments short and informative.
- Do not use decorative icons or emojis in source code, comments, or Markdown files.
- Avoid excessive blank lines.
- Handle errors explicitly.
- Do not use `unwrap()` or `expect()` in production paths unless justified.

## Security

- Never hardcode credentials or API keys.
- Never log secrets or authentication tokens.
- Do not store provider OAuth tokens in SQLite or configuration files.
- Use the operating system keyring when secret storage is required.
- Do not collect prompts, responses, or source-code contents by default.
- Do not implement automated quota-limit evasion.
- Do not depend on undocumented private APIs for critical functionality.

## Provider Integrations

Each provider must have an independent integration module.

Provider capabilities must be verified before implementation.

Distinguish between:
- Official usage data
- Local session data
- Estimated data
- Unsupported data

Never present estimated or unavailable data as verified usage.

## Cross-Platform Support

- Support Windows and Ubuntu.
- Avoid hardcoded operating-system paths.
- Use platform-aware path handling.
- Keep platform-specific code isolated.
- Test platform-dependent behavior where possible.

## Development Workflow

Before modifying code:
1. Inspect the existing implementation.
2. Understand related modules.
3. Identify the smallest appropriate change.
4. Explain intended changes when the task is substantial.

After modifying code:
1. Run relevant tests.
2. Run `cargo fmt --check`.
3. Run `cargo clippy -- -D warnings` when applicable.
4. Report changed files and verification results.

Do not modify unrelated files.

## Scope Restrictions

- No web dashboard.
- No frontend framework.
- No cloud backend.
- No unnecessary microservices.
- No project content indexing.
- No automatic credential extraction from provider applications.

Keep AgentDeck focused on terminal-based AI provider and account management.
