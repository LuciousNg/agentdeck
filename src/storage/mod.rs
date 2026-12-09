pub mod accounts;
pub mod backup;
pub mod config;
pub mod usage_history;

use std::fmt::Write as _;
use std::fs::{DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use crate::error::AppError;

pub(crate) fn create_private_dir(path: &Path, action: &str) -> Result<(), AppError> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }

    builder
        .create(path)
        .map_err(|err| AppError::io(action, Some(path.to_path_buf()), err))
}

pub(crate) fn write_new_private_file(
    path: &Path,
    content: &str,
    action: &str,
) -> Result<(), AppError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options.open(path).map_err(|err| {
        if err.kind() == io::ErrorKind::AlreadyExists {
            AppError::ConfigAlreadyExists(path.to_path_buf())
        } else {
            AppError::io(action, Some(path.to_path_buf()), err)
        }
    })?;

    file.write_all(content.as_bytes())
        .map_err(|err| AppError::io(action, Some(path.to_path_buf()), err))
}

pub(crate) fn write_private_file(path: &Path, content: &str, action: &str) -> Result<(), AppError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_private_dir(parent, "create parent directory")?;
    }

    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options
        .open(path)
        .map_err(|err| AppError::io(action, Some(path.to_path_buf()), err))?;

    file.write_all(content.as_bytes())
        .map_err(|err| AppError::io(action, Some(path.to_path_buf()), err))
}

pub(crate) fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}
