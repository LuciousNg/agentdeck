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
            "agentdeck_int_{prefix}_{}_{nanos}_{seq}",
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

fn bin_command(temp: &TempDir) -> Command {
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
    cmd
}

fn stdout_str(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr_str(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn cli_help_and_version_work() {
    let temp = TempDir::new("help_version");

    let help = bin_command(&temp)
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    let help_out = stdout_str(&help);
    assert!(help_out.contains("agentdeck") || help_out.contains("AI coding providers"));
    assert!(help_out.contains("config"));

    let version = bin_command(&temp)
        .arg("--version")
        .output()
        .expect("run --version");
    assert!(version.status.success());
    assert!(stdout_str(&version).contains("agentdeck"));

    let cfg_help = bin_command(&temp)
        .args(["config", "--help"])
        .output()
        .expect("run config --help");
    assert!(cfg_help.status.success());
    let cfg_help_out = stdout_str(&cfg_help);
    assert!(cfg_help_out.contains("path"));
    assert!(cfg_help_out.contains("init"));
    assert!(cfg_help_out.contains("show"));
    assert!(cfg_help_out.contains("validate"));
}

#[test]
fn config_path_uses_platform_env_dirs() {
    let temp = TempDir::new("config_path");
    let output = bin_command(&temp)
        .args(["config", "path"])
        .output()
        .expect("run config path");
    assert!(output.status.success());

    let out = stdout_str(&output);
    let expected_cfg = temp.path().join("cfg").join("agentdeck");
    let expected_data = temp.path().join("data").join("agentdeck");
    assert!(out.contains(&format!("config_dir: {}", expected_cfg.display())));
    assert!(out.contains(&format!("data_dir: {}", expected_data.display())));
    assert!(out.contains(&format!(
        "config_file: {}",
        expected_cfg.join("config.toml").display()
    )));
    assert!(out.contains(&format!(
        "usage_history_file: {}",
        expected_data.join("usage_history.toml").display()
    )));
}

#[test]
fn config_init_show_and_validate_lifecycle() {
    let temp = TempDir::new("lifecycle");

    let default_validate = bin_command(&temp)
        .args(["config", "validate"])
        .output()
        .expect("validate default");
    assert!(default_validate.status.success());
    assert!(stdout_str(&default_validate).contains("default configuration is valid"));

    let default_show = bin_command(&temp)
        .args(["config", "show"])
        .output()
        .expect("show default");
    assert!(default_show.status.success());
    let show_out = stdout_str(&default_show);
    assert!(show_out.contains("source: default"));
    assert!(show_out.contains("output_format: text"));
    assert!(show_out.contains("refresh_interval_secs: 60"));

    let init = bin_command(&temp)
        .args(["config", "init"])
        .output()
        .expect("config init");
    assert!(init.status.success());

    let init_again = bin_command(&temp)
        .args(["config", "init"])
        .output()
        .expect("config init second time");
    assert!(!init_again.status.success());
    assert!(stderr_str(&init_again).contains("configuration file already exists"));

    let validate = bin_command(&temp)
        .args(["config", "validate"])
        .output()
        .expect("validate created");
    assert!(validate.status.success());
    assert!(stdout_str(&validate).contains("Configuration is valid"));
}

#[test]
fn config_init_handles_relative_filename_without_parent_dir() {
    let temp = TempDir::new("relative_init");

    let init = bin_command(&temp)
        .current_dir(temp.path())
        .args(["--config", "local.toml", "config", "init"])
        .output()
        .expect("config init relative");
    assert!(init.status.success(), "stderr: {}", stderr_str(&init));
    assert!(temp.path().join("local.toml").is_file());
}

#[test]
fn config_show_supports_json_output_format() {
    let temp = TempDir::new("json_show");
    let cfg_path = temp.path().join("custom.toml");
    fs::write(
        &cfg_path,
        "output_format = \"json\"\nrefresh_interval_secs = 30\n",
    )
    .expect("write custom config");

    let output = bin_command(&temp)
        .arg("--config")
        .arg(&cfg_path)
        .args(["config", "show"])
        .output()
        .expect("run config show json");
    assert!(output.status.success(), "stderr: {}", stderr_str(&output));

    let out = stdout_str(&output);
    assert!(out.contains("\"source\":\"file\""));
    assert!(out.contains("\"output_format\":\"json\""));
    assert!(out.contains("\"refresh_interval_secs\":30"));
}

#[test]
fn config_errors_are_clear_for_missing_syntax_unknown_and_range() {
    let temp = TempDir::new("errors");

    let missing_path = temp.path().join("missing.toml");
    let missing = bin_command(&temp)
        .arg("--config")
        .arg(&missing_path)
        .args(["config", "validate"])
        .output()
        .expect("validate missing");
    assert!(!missing.status.success());
    assert!(stderr_str(&missing).contains("configuration file not found"));

    let bad_syntax_path = temp.path().join("bad_syntax.toml");
    fs::write(&bad_syntax_path, "output_format = [unclosed").expect("write bad syntax");
    let bad_syntax = bin_command(&temp)
        .arg("--config")
        .arg(&bad_syntax_path)
        .args(["config", "validate"])
        .output()
        .expect("validate bad syntax");
    assert!(!bad_syntax.status.success());
    assert!(stderr_str(&bad_syntax).contains("invalid configuration syntax"));

    let unknown_path = temp.path().join("unknown.toml");
    fs::write(&unknown_path, "unexpected_key = 123\n").expect("write unknown key");
    let unknown = bin_command(&temp)
        .arg("--config")
        .arg(&unknown_path)
        .args(["config", "validate"])
        .output()
        .expect("validate unknown key");
    assert!(!unknown.status.success());
    assert!(stderr_str(&unknown).contains("invalid configuration syntax"));

    let out_of_range_path = temp.path().join("range.toml");
    fs::write(&out_of_range_path, "refresh_interval_secs = 2\n").expect("write out of range");
    let out_of_range = bin_command(&temp)
        .arg("--config")
        .arg(&out_of_range_path)
        .args(["config", "validate"])
        .output()
        .expect("validate range");
    assert!(!out_of_range.status.success());
    assert!(stderr_str(&out_of_range).contains("configuration validation error"));
}

#[test]
fn verbose_logs_diagnostics_to_stderr_only() {
    let temp = TempDir::new("verbose");
    let output = bin_command(&temp)
        .args(["--verbose", "config", "path"])
        .output()
        .expect("run verbose config path");
    assert!(output.status.success());
    assert!(stderr_str(&output).contains("[debug][startup]"));
    assert!(!stdout_str(&output).contains("[debug]"));
}
