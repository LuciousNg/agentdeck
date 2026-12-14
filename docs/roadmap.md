# AgentDeck Roadmap

## Project Goal

Build a personal, local-first, terminal-only application for managing AI coding providers and account profiles on Windows and Ubuntu.

Initial providers:
- OpenAI Codex
- Anthropic Claude Code
- Google Antigravity
- Google Gemini CLI

## Workflow

Each task follows this sequence:

1. Plan: define scope and acceptance criteria.
2. Research: verify provider behavior and technical assumptions.
3. Implement: make a focused change on a dedicated branch.
4. Verify: run tests, formatting, linting, and platform checks.
5. Review: inspect the diff and update documentation.
6. Commit: use a descriptive conventional commit message.
7. Close: update the GitHub Issue and milestone status.

Do not combine several unrelated features into one task.

## Milestones

### M0 — Research and Architecture

Status: Completed

Goals:
- Research all four providers.
- Verify installation, authentication, account-management, and usage capabilities.
- Finalize the source structure and provider boundary.
- Define storage and security rules.
- Document unresolved limitations.

Deliverables:
- `architecture.md`
- `database.md`
- `security.md`
- `provider-support.md`
- `roadmap.md`
- `decisions/0001-terminal-only.md`

Exit criteria:
- Provider capabilities are evidence-based.
- Credential handling boundaries are clear.
- The first implementation scope is small and testable.

### M1 — Core Foundation

Status: Completed

Planned scope:
- Establish Rust modules.
- Implement CLI parsing and help output.
- Add configuration loading and validation.
- Add shared error handling and logging.
- Add platform-aware paths.
- Add storage only where justified by the first use cases.

Exit criteria:
- Application builds on Windows and Ubuntu.
- CLI help and version commands work.
- Configuration errors are clear.
- Automated tests pass.

### M2 — Account Management

Status: Completed

Planned scope:
- Define account profile and alias model.
- Implement list, add, rename, and remove for AgentDeck-managed profiles.
- Implement provider operations only where supported.
- Add safe backup and restore for AgentDeck metadata.

Exit criteria:
- Account metadata is validated.
- Provider credentials are not copied into AgentDeck storage.
- Unsupported switching is clearly reported.

### M3 — Provider Integration

Status: Completed

Planned scope:
- Implement adapters independently.
- Start with the provider that has the clearest supported interfaces.
- Add installation and authentication checks.
- Add integration tests using mocks and fixtures.
- Document capability differences.

Exit criteria:
- Each implemented capability has evidence and tests.
- A missing provider does not break other providers.

### M4 — Usage Monitor and TUI

Status: Completed

Planned scope:
- Collect supported usage data.
- Preserve data source and metric units.
- Add usage history only where useful.
- Add a compact interactive terminal interface if the CLI workflows are stable.

Exit criteria:
- Official, local, and estimated data are clearly distinguished.
- Unsupported data is never displayed as zero.
- TUI uses the same application services as the CLI.

### M5 — Testing and Release

Status: In progress

Done so far:
- GitHub Actions CI runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` on Windows and Ubuntu.
- Credential and data handling reviewed: no provider credentials stored or read, backups and `data delete` exclude provider profile directories.
- Release workflow builds Windows and Ubuntu archives with `--locked` and SHA-256 checksums when a `v*` tag is pushed.
- Installation, uninstallation, and release steps documented in `docs/install.md`; changes recorded in `CHANGELOG.md`.

- First tagged release `v0.1.0` pushed (2026-12-14).
- Manual run on a real Ubuntu machine: `status`, `usage`, `account`, `backup`, `config`, and `data delete` work; config and data files are created with mode `600` and the profiles directory with `700`; XDG paths are respected.
- `agy usage --json` verified against a local agy 1.5.27 installation (weekly quota parsed as `official`).

Remaining:
- Manual check of the interactive TUI (`agentdeck tui`) on Ubuntu and Windows.
- Check the archives and checksums published on the GitHub Releases page for `v0.1.0`.

Planned scope:
- Test Windows and Ubuntu.
- Review credential and data handling.
- Add CI checks.
- Prepare release builds and installation instructions.
- Complete user documentation.

Exit criteria:
- Build, tests, formatting, and linting pass.
- Known provider limitations are documented.
- Release artifacts are reproducible.

## Git Workflow

Branches:
- `main`: stable branch.
- `feat/<name>`: new functionality.
- `fix/<name>`: bug fixes.
- `docs/<name>`: documentation changes.

Recommended sequence:

```bash
git checkout main
git pull
git checkout -b docs/m0-provider-research
```

After the task:

```bash
cargo fmt --check
cargo test
cargo clippy -- -D warnings
git status
git add .
git commit -m "docs: document provider research"
git push -u origin docs/m0-provider-research
```

Use a Pull Request for review before merging into `main`, even for a personal project.

## GitHub Project Board

Recommended statuses:
- Backlog
- Ready
- In Progress
- In Review
- Done

Recommended labels:
- `milestone:m0` through `milestone:m5`
- `type:research`
- `type:feature`
- `type:bug`
- `type:documentation`
- `priority:high`
- `priority:medium`
- `priority:low`

Each issue should have one primary objective and explicit acceptance criteria.

## Progress Reporting

At the end of each task, record:
- What changed.
- Files changed.
- Tests and checks run.
- Known limitations.
- Next task.

Estimates should be updated after M0 research. Do not treat initial time estimates as commitments.
