use std::fmt;
use std::io;
use std::path::PathBuf;

/// Application-wide error type for AgentDeck.
#[derive(Debug)]
pub enum AppError {
    /// Failed to resolve required OS directories.
    PathResolution(String),
    /// Filesystem I/O error with context.
    Io {
        action: String,
        path: Option<PathBuf>,
        source: io::Error,
    },
    /// Failed to parse TOML configuration.
    ConfigParse {
        path: PathBuf,
        source: toml::de::Error,
    },
    /// Failed to serialize TOML configuration.
    ConfigSerialize(toml::ser::Error),
    /// Configuration failed semantic validation.
    ConfigValidation(String),
    /// Requested configuration file already exists when creating a new one.
    ConfigAlreadyExists(PathBuf),
    /// Explicitly specified configuration file does not exist.
    ConfigNotFound(PathBuf),
    /// Account metadata failed validation.
    AccountValidation(String),
    /// Account profile already exists for the given provider and alias.
    AccountAlreadyExists { provider: String, alias: String },
    /// Account profile was not found for the given provider and alias.
    AccountNotFound { provider: String, alias: String },
    /// Provider does not support the requested capability natively.
    UnsupportedCapability {
        provider: String,
        capability: String,
        guidance: String,
    },
    /// Failed to parse TOML backup file.
    BackupParse {
        path: PathBuf,
        source: toml::de::Error,
    },
    /// Backup file failed schema or semantic validation.
    BackupValidation(String),
}

impl AppError {
    pub fn io(action: impl Into<String>, path: Option<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            action: action.into(),
            path,
            source,
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathResolution(msg) => write!(f, "path resolution error: {msg}"),
            Self::Io {
                action,
                path: Some(path),
                source,
            } => write!(f, "failed to {action} '{}': {source}", path.display()),
            Self::Io {
                action,
                path: None,
                source,
            } => write!(f, "failed to {action}: {source}"),
            Self::ConfigParse { path, source } => {
                write!(
                    f,
                    "invalid configuration syntax in '{}': {source}",
                    path.display()
                )
            }
            Self::ConfigSerialize(source) => {
                write!(f, "failed to serialize configuration: {source}")
            }
            Self::ConfigValidation(msg) => write!(f, "configuration validation error: {msg}"),
            Self::ConfigAlreadyExists(path) => {
                write!(
                    f,
                    "configuration file already exists at '{}'; run 'agentdeck config validate' to check it",
                    path.display()
                )
            }
            Self::ConfigNotFound(path) => {
                write!(
                    f,
                    "configuration file not found at '{}'; run 'agentdeck --config {} config init' or check the path",
                    path.display(),
                    path.display()
                )
            }
            Self::AccountValidation(msg) => write!(f, "account validation error: {msg}"),
            Self::AccountAlreadyExists { provider, alias } => {
                write!(
                    f,
                    "account profile '{alias}' already exists for provider '{provider}'"
                )
            }
            Self::AccountNotFound { provider, alias } => {
                write!(
                    f,
                    "account profile '{alias}' not found for provider '{provider}'"
                )
            }
            Self::UnsupportedCapability {
                provider,
                capability,
                guidance,
            } => {
                write!(
                    f,
                    "{capability} is not supported natively for '{provider}': {guidance}"
                )
            }
            Self::BackupParse { path, source } => {
                write!(f, "invalid backup syntax in '{}': {source}", path.display())
            }
            Self::BackupValidation(msg) => write!(f, "backup validation error: {msg}"),
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::ConfigParse { source, .. } | Self::BackupParse { source, .. } => Some(source),
            Self::ConfigSerialize(source) => Some(source),
            Self::PathResolution(_)
            | Self::ConfigValidation(_)
            | Self::ConfigAlreadyExists(_)
            | Self::ConfigNotFound(_)
            | Self::AccountValidation(_)
            | Self::AccountAlreadyExists { .. }
            | Self::AccountNotFound { .. }
            | Self::UnsupportedCapability { .. }
            | Self::BackupValidation(_) => None,
        }
    }
}
