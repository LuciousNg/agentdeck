# Provider Support Matrix

## Status

Research tracker for M0. Entries marked `Not verified` must not be treated as implemented or supported.

## Providers in Scope

- OpenAI Codex
- Anthropic Claude Code
- Google Antigravity
- Google Gemini CLI

## Capability Definitions

- Detect installation: determine whether the CLI or application is installed.
- Check authentication: inspect sign-in state through a supported mechanism.
- List accounts: enumerate profiles through a supported mechanism.
- Switch account: change the active account through a supported mechanism.
- Usage: collect usage data from an official or documented source.
- Local session data: read documented local metadata without collecting conversation content.

## Initial Matrix

| Capability | Codex | Claude Code | Antigravity | Gemini CLI |
|---|---|---|---|---|
| Detect installation | To research | To research | To research | To research |
| Check authentication | To research | To research | To research | To research |
| List accounts | To research | To research | To research | To research |
| Switch account | To research | To research | To research | To research |
| Official usage or quota | To research | To research | To research | To research |
| Local session metadata | To research | To research | To research | To research |

Do not mark a capability as supported until the exact command, API, or documented data source has been verified.

## Research Record Template

For each provider, record:

### Provider name

- Official documentation:
- CLI installation detection:
- Authentication status command or interface:
- Account listing support:
- Account switching support:
- Usage or quota source:
- Local metadata location, if documented:
- Platform differences:
- Terms or policy constraints:
- Known limitations:
- Research date:
- Verification status:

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
