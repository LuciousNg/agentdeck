//! Drives an interactive provider CLI inside a pseudo-terminal, the way a user would:
//! wait for the prompt, type a slash command, and read what the CLI draws on screen.
//! Used only where the provider shows quota exclusively inside its interactive session.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

use crate::providers::exec::{ExecError, PtyStep};

/// Large enough that provider dialogs are never cut off or wrapped.
const PTY_ROWS: u16 = 60;
const PTY_COLS: u16 = 160;
const TICK: Duration = Duration::from_millis(40);
/// Terminal "where is the cursor?" query that Ink-based CLIs send and wait on.
const CURSOR_QUERY: &[u8] = b"\x1b[6n";

pub fn run_script(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    steps: &[PtyStep],
    timeout: Duration,
) -> Result<String, ExecError> {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: PTY_ROWS,
            cols: PTY_COLS,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(io_error)?;

    let mut cmd = command_for(program, args);
    cmd.cwd(cwd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLUMNS", PTY_COLS.to_string());
    cmd.env("LINES", PTY_ROWS.to_string());
    cmd.env("NO_UPDATE_NOTIFIER", "1");

    let mut child = pair.slave.spawn_command(cmd).map_err(io_error)?;
    drop(pair.slave);

    let reader = pair.master.try_clone_reader().map_err(io_error)?;
    let mut writer = pair.master.take_writer().map_err(io_error)?;
    let rx = spawn_reader(reader);

    let mut screen = vt100::Parser::new(PTY_ROWS, PTY_COLS, 0);
    let deadline = Instant::now() + timeout;
    let result = play(&mut screen, &rx, writer.as_mut(), steps, deadline);

    let _ = child.kill();
    let _ = child.wait();
    drop(writer);
    drop(pair.master);

    result.map(|()| screen.screen().contents())
}

fn play(
    screen: &mut vt100::Parser,
    rx: &Receiver<Vec<u8>>,
    writer: &mut dyn Write,
    steps: &[PtyStep],
    deadline: Instant,
) -> Result<(), ExecError> {
    for step in steps {
        match *step {
            PtyStep::Send(text) => {
                writer
                    .write_all(text.as_bytes())
                    .and_then(|()| writer.flush())
                    .map_err(ExecError::Io)?;
                pump(screen, rx, writer, TICK);
            }
            PtyStep::Sleep(duration) => {
                let until = (Instant::now() + duration).min(deadline);
                while Instant::now() < until {
                    pump(screen, rx, writer, TICK);
                }
            }
            PtyStep::WaitFor(needle) => loop {
                if screen.screen().contents().contains(needle) {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err(ExecError::Timeout(deadline.elapsed()));
                }
                if !pump(screen, rx, writer, TICK) {
                    return Err(ExecError::Io(std::io::Error::other(format!(
                        "the program exited before showing '{needle}'"
                    ))));
                }
            },
        }
    }
    Ok(())
}

/// Feeds output into the screen for up to `wait`. Returns `false` once the program has exited.
fn pump(
    screen: &mut vt100::Parser,
    rx: &Receiver<Vec<u8>>,
    writer: &mut dyn Write,
    wait: Duration,
) -> bool {
    match rx.recv_timeout(wait) {
        Ok(chunk) => {
            feed(screen, writer, &chunk);
            while let Ok(more) = rx.try_recv() {
                feed(screen, writer, &more);
            }
            true
        }
        Err(mpsc::RecvTimeoutError::Timeout) => true,
        Err(mpsc::RecvTimeoutError::Disconnected) => false,
    }
}

fn feed(screen: &mut vt100::Parser, writer: &mut dyn Write, chunk: &[u8]) {
    screen.process(chunk);
    if chunk.windows(CURSOR_QUERY.len()).any(|w| w == CURSOR_QUERY) {
        let (row, col) = screen.screen().cursor_position();
        let _ = write!(writer, "\x1b[{};{}R", row + 1, col + 1);
        let _ = writer.flush();
    }
}

fn spawn_reader(mut reader: Box<dyn Read + Send>) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    rx
}

/// npm installs `.cmd` shims on Windows, which only `cmd.exe` can start.
fn command_for(program: &Path, args: &[&str]) -> CommandBuilder {
    let is_batch = program
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let mut cmd = if cfg!(target_os = "windows") && is_batch {
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.arg("/C");
        cmd.arg(program);
        cmd
    } else {
        CommandBuilder::new(program)
    };
    cmd.args(args);
    cmd
}

fn io_error(err: impl std::fmt::Display) -> ExecError {
    ExecError::Io(std::io::Error::other(err.to_string()))
}
