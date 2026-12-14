use std::env;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout for quota commands that contact the provider's servers (`agy usage --json` takes 4-5 s).
pub const USAGE_COMMAND_TIMEOUT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub enum ExecError {
    Timeout(Duration),
    Io(io::Error),
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout(duration) => {
                write!(f, "command timed out after {}ms", duration.as_millis())
            }
            Self::Io(err) => write!(f, "process execution failed: {err}"),
        }
    }
}

/// One step of a scripted pseudo-terminal session (see [`CommandRunner::run_pty`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtyStep {
    /// Wait until the rendered screen contains this text.
    WaitFor(&'static str),
    /// Type these bytes into the terminal.
    Send(&'static str),
    /// Let the program keep rendering for this long.
    Sleep(Duration),
}

/// Abstraction over executable discovery and bounded-timeout process execution.
pub trait CommandRunner: Sync {
    fn find_executable(&self, name: &str) -> Option<PathBuf>;
    fn run(
        &self,
        program: &Path,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, ExecError>;

    /// Starts `program`, writes `input` to its stdin (kept open), and collects stdout
    /// until `done` accepts the output so far, the process exits, or `timeout` passes.
    /// The process is stopped afterwards. Used for line-based JSON-RPC servers.
    fn converse(
        &self,
        program: &Path,
        args: &[&str],
        input: &str,
        done: &dyn Fn(&str) -> bool,
        timeout: Duration,
    ) -> Result<String, ExecError>;

    /// Runs `program` inside a pseudo-terminal, plays `steps` (typing slash commands like a
    /// user would), and returns the text of the final screen. The process is stopped afterwards.
    fn run_pty(
        &self,
        program: &Path,
        args: &[&str],
        cwd: &Path,
        steps: &[PtyStep],
        timeout: Duration,
    ) -> Result<String, ExecError>;
}

/// Production command runner backed by OS `PATH` lookup and `std::process::Command`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn find_executable(&self, name: &str) -> Option<PathBuf> {
        find_executable_in_path(name)
    }

    fn run(
        &self,
        program: &Path,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutput, ExecError> {
        run_with_timeout(program, args, timeout)
    }

    fn converse(
        &self,
        program: &Path,
        args: &[&str],
        input: &str,
        done: &dyn Fn(&str) -> bool,
        timeout: Duration,
    ) -> Result<String, ExecError> {
        converse_with_timeout(program, args, input, done, timeout)
    }

    fn run_pty(
        &self,
        program: &Path,
        args: &[&str],
        cwd: &Path,
        steps: &[PtyStep],
        timeout: Duration,
    ) -> Result<String, ExecError> {
        crate::providers::pty::run_script(program, args, cwd, steps, timeout)
    }
}

pub fn find_executable_in_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }

    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        if let Some(found) = resolve_in_dir(&dir, name) {
            return Some(found);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn resolve_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
    resolve_with_pathext(dir, name, &pathext)
}

/// Resolves `name` in `dir` using Windows `PATHEXT` rules. An extensionless file is never
/// returned because npm installs a non-runnable `sh` shim next to `name.cmd`.
#[cfg(target_os = "windows")]
fn resolve_with_pathext(dir: &Path, name: &str, pathext: &str) -> Option<PathBuf> {
    if Path::new(name).extension().is_some() {
        let direct = dir.join(name);
        return direct.is_file().then_some(direct);
    }

    pathext
        .split(';')
        .filter(|ext| !ext.is_empty())
        .map(|ext| dir.join(format!("{name}{ext}")))
        .find(|candidate| candidate.is_file())
}

#[cfg(not(target_os = "windows"))]
fn resolve_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let candidate = dir.join(name);
    let meta = std::fs::metadata(&candidate).ok()?;
    if meta.is_file() && (meta.permissions().mode() & 0o111 != 0) {
        Some(candidate)
    } else {
        None
    }
}

pub fn run_with_timeout(
    program: &Path,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, ExecError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(ExecError::Io)?;

    let stdout_handle = child.stdout.take().map(spawn_pipe_reader);
    let stderr_handle = child.stderr.take().map(spawn_pipe_reader);

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    join_pipe_reader(stdout_handle);
                    join_pipe_reader(stderr_handle);
                    return Err(ExecError::Timeout(timeout));
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                join_pipe_reader(stdout_handle);
                join_pipe_reader(stderr_handle);
                return Err(ExecError::Io(err));
            }
        }
    };

    let stdout = join_pipe_reader(stdout_handle);
    let stderr = join_pipe_reader(stderr_handle);

    Ok(CommandOutput {
        status_code: status.code(),
        success: status.success(),
        stdout,
        stderr,
    })
}

pub fn converse_with_timeout(
    program: &Path,
    args: &[&str],
    input: &str,
    done: &dyn Fn(&str) -> bool,
    timeout: Duration,
) -> Result<String, ExecError> {
    use std::io::Write;
    use std::sync::mpsc;

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(ExecError::Io)?;

    let mut stdin = child.stdin.take();
    if let Some(pipe) = stdin.as_mut()
        && let Err(err) = pipe.write_all(input.as_bytes()).and_then(|()| pipe.flush())
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ExecError::Io(err));
    }

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    if let Some(mut stdout) = child.stdout.take() {
        thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
    }

    let start = Instant::now();
    let mut collected = Vec::new();
    let outcome = loop {
        while let Ok(chunk) = rx.try_recv() {
            collected.extend_from_slice(&chunk);
        }
        let text = String::from_utf8_lossy(&collected);
        if done(&text) {
            break Ok(());
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                // Drain what the process wrote before exiting.
                while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(100)) {
                    collected.extend_from_slice(&chunk);
                }
                break Ok(());
            }
            Ok(None) if start.elapsed() >= timeout => break Err(ExecError::Timeout(timeout)),
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(err) => break Err(ExecError::Io(err)),
        }
    };

    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    outcome.map(|()| String::from_utf8_lossy(&collected).into_owned())
}

fn spawn_pipe_reader<R: Read + Send + 'static>(mut reader: R) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

fn join_pipe_reader(handle: Option<thread::JoinHandle<String>>) -> String {
    handle.and_then(|h| h.join().ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_executable_name_returns_none() {
        assert!(find_executable_in_path("").is_none());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_skips_extensionless_npm_shim() {
        let dir = env::temp_dir().join(format!("agentdeck_pathext_{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let shim = dir.join("codex");
        let cmd = dir.join("codex.cmd");
        assert!(std::fs::write(&shim, "#!/bin/sh\n").is_ok());

        let pathext = ".com;.exe;.bat;.cmd";
        assert_eq!(resolve_with_pathext(&dir, "codex", pathext), None);

        assert!(std::fs::write(&cmd, "@echo off\r\n").is_ok());
        assert_eq!(
            resolve_with_pathext(&dir, "codex", pathext),
            Some(cmd.clone())
        );
        assert_eq!(resolve_with_pathext(&dir, "codex.cmd", pathext), Some(cmd));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
