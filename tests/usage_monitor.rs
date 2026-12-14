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
fn usage_records_and_shows_quota_bars_for_installed_providers_only() {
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

    // Claude Code is installed but has no non-interactive quota command; Codex is not installed.
    #[cfg(unix)]
    write_mock_cli(&bin_dir, "claude", "exit 0");
    #[cfg(windows)]
    write_mock_cli(&bin_dir, "claude", "exit /b 0");

    let first = bin_command(&temp, &bin_dir)
        .env("CODEX_HOME", &codex_home)
        .args(["usage"])
        .output()
        .expect("run usage");
    assert!(first.status.success(), "stderr: {}", stderr_str(&first));

    // A second run records another snapshot, so the history now holds two quota rows.
    let output = bin_command(&temp, &bin_dir)
        .env("CODEX_HOME", &codex_home)
        .args(["usage"])
        .output()
        .expect("run usage again");
    assert!(output.status.success(), "stderr: {}", stderr_str(&output));

    let out = stdout_str(&output);
    assert!(out.contains("Google Antigravity (antigravity)"), "{out}");
    assert_eq!(out.matches("gemini-weekly").count(), 2, "{out}");
    assert!(
        out.contains("78% left · resets 2026-12-09 22:00 UTC"),
        "{out}"
    );
    assert!(out.contains("█"), "{out}");
    assert!(out.contains("Anthropic Claude Code (claude)"), "{out}");
    assert!(out.contains("no quota data"), "{out}");
    assert!(out.contains("run /usage inside claude"), "{out}");
    assert!(!out.contains("percent"), "{out}");
    assert!(!out.contains("unsupported"), "{out}");
    assert!(
        !out.contains("codex") && !out.contains("Gemini CLI"),
        "uninstalled providers must be hidden: {out}"
    );

    let limited = bin_command(&temp, &bin_dir)
        .args(["usage", "--provider", "antigravity", "--limit", "1"])
        .output()
        .expect("run usage --limit 1");
    assert!(limited.status.success(), "stderr: {}", stderr_str(&limited));
    let limited_out = stdout_str(&limited);
    assert_eq!(
        limited_out.matches("gemini-weekly").count(),
        1,
        "{limited_out}"
    );
    assert!(!limited_out.contains("Claude"), "{limited_out}");

    // An explicitly requested provider that is not installed is reported, not shown as empty data.
    let codex = bin_command(&temp, &bin_dir)
        .args(["usage", "--provider", "codex"])
        .output()
        .expect("run usage --provider codex");
    assert!(codex.status.success(), "stderr: {}", stderr_str(&codex));
    assert!(stdout_str(&codex).contains("is not installed"));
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
