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
            "agentdeck_m3_{prefix}_{}_{nanos}_{seq}",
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
    #[cfg(target_os = "windows")]
    {
        cmd.env("APPDATA", &cfg_dir);
        cmd.env("LOCALAPPDATA", &data_dir);
    }
    #[cfg(not(target_os = "windows"))]
    {
        cmd.env("XDG_CONFIG_HOME", &cfg_dir);
        cmd.env("XDG_DATA_HOME", &data_dir);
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
    // Mirror npm's layout: a non-runnable extensionless sh shim next to the .cmd shim.
    fs::write(bin_dir.join(name), "#!/bin/sh\n").expect("write mock sh shim");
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
fn status_reports_all_missing_providers_cleanly() {
    let temp = TempDir::new("all_missing");
    let empty_bin = temp.path().join("empty_bin");
    fs::create_dir_all(&empty_bin).expect("create empty bin");

    let output = bin_command(&temp, &empty_bin)
        .arg("status")
        .output()
        .expect("run status");
    assert!(output.status.success(), "stderr: {}", stderr_str(&output));

    let out = stdout_str(&output);
    assert!(out.contains("OpenAI Codex (codex)"));
    assert!(out.contains("Anthropic Claude Code (claude)"));
    assert!(out.contains("Google Antigravity (antigravity)"));
    assert!(out.contains("Google Gemini CLI (gemini)"));
    assert_eq!(out.matches("install: not installed").count(), 4);
}

#[test]
fn status_detects_installed_fixtures_and_isolates_missing_providers() {
    let temp = TempDir::new("fixtures");
    let bin_dir = temp.path().join("bin");
    fs::create_dir_all(&bin_dir).expect("create bin dir");

    #[cfg(unix)]
    {
        write_mock_cli(
            &bin_dir,
            "codex",
            r#"
if [ "$1" = "--version" ]; then
  echo "codex 0.25.0"
  exit 0
fi
if [ "$1" = "login" ] && [ "$2" = "status" ]; then
  echo "Logged in using ChatGPT"
  exit 0
fi
exit 1
"#,
        );
        write_mock_cli(
            &bin_dir,
            "claude",
            r#"
if [ "$1" = "--version" ]; then
  echo "2.1.318 (Claude Code)"
  exit 0
fi
if [ "$1" = "auth" ] && [ "$2" = "status" ]; then
  echo '{"loggedIn":true,"authMethod":"claude.ai","email":"hidden@example.com"}'
  exit 0
fi
exit 1
"#,
        );
    }

    #[cfg(windows)]
    {
        write_mock_cli(
            &bin_dir,
            "codex",
            "if \"%1\"==\"--version\" (echo codex 0.25.0 & exit /b 0)\r\nif \"%1\"==\"login\" (echo Logged in using ChatGPT & exit /b 0)\r\nexit /b 1",
        );
        write_mock_cli(
            &bin_dir,
            "claude",
            "if \"%1\"==\"--version\" (echo 2.1.318 ^(Claude Code^) & exit /b 0)\r\nif \"%1\"==\"auth\" (echo {\"loggedIn\":true,\"authMethod\":\"claude.ai\",\"email\":\"hidden@example.com\"} & exit /b 0)\r\nexit /b 1",
        );
    }

    let output = bin_command(&temp, &bin_dir)
        .arg("status")
        .output()
        .expect("run status with fixtures");
    assert!(output.status.success(), "stderr: {}", stderr_str(&output));

    let out = stdout_str(&output);
    assert!(out.contains("version: codex 0.25.0"));
    assert!(out.contains("auth: authenticated (chatgpt)"));
    assert!(out.contains("version: 2.1.318 (Claude Code)"));
    assert!(out.contains("auth: authenticated (claude.ai)"));
    assert!(!out.contains("hidden@example.com"));
    assert_eq!(out.matches("install: not installed").count(), 2);

    // Verify JSON output filtered to claude.
    let cfg_path = temp.path().join("json.toml");
    fs::write(&cfg_path, "output_format = \"json\"\n").expect("write json cfg");
    let json_output = bin_command(&temp, &bin_dir)
        .arg("--config")
        .arg(&cfg_path)
        .args(["status", "--provider", "claude"])
        .output()
        .expect("run json status");
    assert!(json_output.status.success());

    let parsed: serde_json::Value =
        serde_json::from_str(&stdout_str(&json_output)).expect("valid json output");
    let arr = parsed.as_array().expect("json array");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["provider"], "claude");
    assert_eq!(arr[0]["auth"]["state"], "authenticated");
    assert_eq!(arr[0]["auth"]["method"], "claude.ai");
}
