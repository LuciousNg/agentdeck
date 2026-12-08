# ADR 0001: Terminal-Only Application

## Status

Accepted

## Context

AgentDeck is a personal tool for managing AI coding providers and account profiles across Windows and Ubuntu.

A web dashboard and local API would add dependencies, maintenance work, and architectural complexity that are not required for the initial personal-use goal.

The reference project, agent-auth, provides a terminal-oriented direction that better matches the intended use.

## Decision

AgentDeck will be terminal-only.

The initial interface will be a CLI. An interactive TUI may be added after core CLI workflows are stable.

The project will not include:
- Web dashboard.
- Browser-based UI.
- Local HTTP API.
- Cloud backend.
- Frontend framework.

Shared application logic must remain independent of the CLI presentation layer so a TUI can reuse it later.

## Consequences

Positive:
- Smaller implementation scope.
- Fewer runtime dependencies.
- Easier cross-platform packaging.
- Simpler local security model.
- Better fit for a personal developer tool.

Trade-offs:
- No browser-based overview.
- Interactive workflows must be designed for terminal use.
- TUI work may require additional terminal-specific testing.

## Follow-up

Review this decision only if a concrete use case cannot be served reasonably through CLI or TUI.
