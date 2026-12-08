# Database Design

## Status

Draft for M0. The schema is provisional and should be revised after provider research and the first account-management design.

## Storage Goals

AgentDeck is a local-first terminal application. Its storage should be:
- Local to the current machine.
- Small and easy to back up.
- Versioned through migrations if SQLite is used.
- Free of provider OAuth tokens and other authentication secrets.
- Limited to metadata needed by AgentDeck.

## Proposed Storage Choices

- SQLite: structured account metadata, provider detection results, and usage snapshots.
- TOML: user preferences and non-secret application configuration.
- OS keyring: only secrets explicitly supplied to AgentDeck when a supported feature requires them.

Do not store provider-managed OAuth credentials in SQLite, TOML, JSON, logs, or backups.

## Proposed Entities

### providers

Represents a supported provider.

Potential fields:
- id
- provider_key
- display_name
- created_at
- updated_at

### installations

Represents a provider CLI or application detected on this machine.

Potential fields:
- id
- provider_id
- executable_path
- version
- detected_at
- status

Executable paths may contain usernames or other local details. Treat database files and diagnostic exports as private local data.

### account_profiles

Represents an AgentDeck profile or alias. It must not contain raw OAuth tokens.

Potential fields:
- id
- provider_id
- alias
- display_label
- provider_account_reference, only if the provider exposes a safe non-secret identifier
- is_active, only if active state can be reliably determined
- created_at
- updated_at

Do not assume that all providers allow AgentDeck to enumerate accounts or determine the active account.

### usage_snapshots

Stores point-in-time usage data from a known source.

Potential fields:
- id
- provider_id
- account_profile_id, nullable
- source_type
- metric_name
- metric_value
- unit
- observed_at
- period_start, nullable
- period_end, nullable
- reset_at, nullable
- confidence_note, nullable

Store raw values and units where possible. Avoid inventing a universal metric when providers report different measures.

### settings

This may be a TOML file rather than a database table. Use it for non-secret preferences such as display format and refresh interval.

## Relationships

```text
providers 1 --- many installations
providers 1 --- many account_profiles
providers 1 --- many usage_snapshots
account_profiles 1 --- many usage_snapshots
```

The account relationship on usage snapshots is optional because some provider usage sources may only report usage for the currently authenticated profile.

## Data Rules

- Store timestamps in UTC.
- Preserve the source and unit of every usage metric.
- Use nullable fields when the provider does not supply a value.
- Never convert unknown values into zero.
- Do not store prompt text, model responses, source code, or full session transcripts.
- Avoid collecting email addresses unless they are essential and explicitly supported.
- Provide a way to delete AgentDeck's local metadata.

## Backup and Restore

Backups should include only AgentDeck configuration and metadata selected by the user. They must exclude secrets and provider-managed authentication files.

Restore should:
- Validate the backup format and version.
- Avoid overwriting provider configuration.
- Show what will be imported before applying changes.
- Preserve a copy of the current AgentDeck data when practical.

## Migration Strategy

If SQLite is selected:
- Use numbered migrations.
- Record the applied schema version.
- Test upgrades from the previous schema.
- Never silently discard user data during migration.

## Open Questions

- Is SQLite necessary for the first release, or can initial account metadata live in TOML?
- Which provider identifiers are safe and stable enough to store?
- Should usage snapshots have a retention limit?
- Should backups use a portable JSON format or SQLite export?

## Acceptance Criteria

The schema is ready for implementation when account metadata, provider installations, and usage provenance can be represented without storing provider credentials or session contents.
