use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "agentdeck_m4_{prefix}_{}_{nanos}_{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn bin_command(temp: &TempDir, path_env: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentdeck"));
    let cfg_dir = temp.path().join("cfg");
    let data_dir = temp.path().join("data");
    let home_dir = temp.path().join("home");
    #[cfg(target_os = "windows")]
    {
        cmd.env("APPDATA", &cfg_dir);
        cmd.env("LOCALAPPDATA", &data_dir);
        cmd.env("USERPROFILE", &home_dir);
    }
    #[cfg(not(target_os = "windows"))]
    {
        cmd.env("XDG_CONFIG_HOME", &cfg_dir);
        cmd.env("XDG_DATA_HOME", &data_dir);
        cmd.env("HOME", &home_dir);
    }
    cmd.env("PATH", path_env);
    cmd
}

#[cfg(unix)]
fn write_mock_cli(bin_dir: &Path, name: &str, unix_body: &str) {
    use std::os::unix::fs::PermissionsExt;

    let path = bin_dir.join(name);
    let script = format!("#!/bin/sh\n{unix_body}\n");
    fs::write(&path, script).expect("write mock script");
    let mut perms = fs::metadata(&path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("chmod");
}

#[cfg(windows)]
fn write_mock_cli(bin_dir: &Path, name: &str, win_body: &str) {
    let path = bin_dir.join(format!("{name}.cmd"));
    let script = format!("@echo off\r\n{win_body}\r\n");
    fs::write(&path, script).expect("write mock cmd");
}

fn stdout_str(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_str(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn usage_distinguishes_official_local_session_and_unsupported_and_records_history() {
    let temp = TempDir::new("usage");
    let bin_dir = temp.path().join("bin");
    fs::create_dir_all(&bin_dir).expect("create bin dir");

    // Set up isolated CODEX_HOME with 2 session files + auth.json (must be excluded).
    let codex_home = temp.path().join("codex_home");
    let codex_sessions = codex_home.join("sessions");
    fs::create_dir_all(&codex_sessions).expect("create codex sessions");
    fs::write(codex_sessions.join("s1.jsonl"), "{}").expect("write s1");
    fs::write(codex_sessions.join("s2.jsonl"), "{}").expect("write s2");
    fs::write(codex_sessions.join("auth.json"), "{\"secret\":true}").expect("write auth.json");

    #[cfg(unix)]
    write_mock_cli(
        &bin_dir,
        "agy",
        r#"
if [ "$1" = "usage" ] && [ "$2" = "--json" ]; then
  echo '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.78,"reset_time":"2026-12-09T22:00:00Z"}]}]}}}'
  exit 0
fi
exit 1
"#,
    );
    #[cfg(windows)]
    write_mock_cli(
        &bin_dir,
        "agy",
        "if \"%1\"==\"usage\" (echo {\"status\":\"SUCCESS\",\"command\":{\"name\":\"usage\",\"data\":{\"groups\":[{\"name\":\"Gemini Models\",\"buckets\":[{\"id\":\"gemini-weekly\",\"window\":\"weekly\",\"remaining_fraction\":0.78,\"reset_time\":\"2026-12-09T22:00:00Z\"}]}]}}} & exit /b 0)\r\nexit /b 1",
    );

    let output = bin_command(&temp, &bin_dir)
        .env("CODEX_HOME", &codex_home)
        .args(["usage", "--record"])
        .output()
        .expect("run usage --record");
    assert!(output.status.success(), "stderr: {}", stderr_str(&output));

    let out = stdout_str(&output);
    assert!(
        out.contains(
            "[official] gemini-weekly: 78 percent_remaining (resets 2026-12-09T22:00:00Z)"
        )
    );
    assert!(out.contains("[local_session] local_session_files: 2 files"));
    assert!(out.contains("official_usage: unsupported"));

    let history = bin_command(&temp, &bin_dir)
        .args(["usage", "history"])
        .output()
        .expect("run usage history");
    assert!(history.status.success(), "stderr: {}", stderr_str(&history));
    let hist_out = stdout_str(&history);
    assert!(hist_out.contains("antigravity | [official] gemini-weekly = 78 percent_remaining"));
    assert!(hist_out.contains("codex | [local_session] local_session_files = 2 files"));
}

#[test]
fn tui_help_works() {
    let temp = TempDir::new("tui_help");
    let empty_bin = temp.path().join("empty_bin");
    fs::create_dir_all(&empty_bin).expect("create empty bin");

    let output = bin_command(&temp, &empty_bin)
        .args(["tui", "--help"])
        .output()
        .expect("run tui --help");
    assert!(output.status.success());
    assert!(stdout_str(&output).contains("interactive terminal interface"));
}
