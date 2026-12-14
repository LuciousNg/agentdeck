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
            "agentdeck_m2_{prefix}_{}_{nanos}_{seq}",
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
fn account_add_list_rename_and_remove_lifecycle() {
    let temp = TempDir::new("lifecycle");

    let empty = bin_command(&temp)
        .args(["account", "list"])
        .output()
        .expect("list empty");
    assert!(empty.status.success());
    assert!(stdout_str(&empty).contains("No account profiles configured."));

    let add_codex = bin_command(&temp)
        .args([
            "account",
            "add",
            "codex",
            "work",
            "--label",
            "Work Codex",
            "--reference",
            "org_work",
        ])
        .output()
        .expect("add codex");
    assert!(
        add_codex.status.success(),
        "stderr: {}",
        stderr_str(&add_codex)
    );

    let add_claude = bin_command(&temp)
        .args(["account", "add", "claude", "personal"])
        .output()
        .expect("add claude");
    assert!(add_claude.status.success());

    let list_all = bin_command(&temp)
        .args(["account", "list"])
        .output()
        .expect("list all");
    assert!(list_all.status.success());
    let list_out = stdout_str(&list_all);
    assert!(list_out.contains("codex / work | label=Work Codex | ref=org_work"));
    assert!(list_out.contains("claude / personal"));

    let list_filtered = bin_command(&temp)
        .args(["account", "list", "--provider", "codex"])
        .output()
        .expect("list filtered");
    assert!(list_filtered.status.success());
    let filtered_out = stdout_str(&list_filtered);
    assert!(filtered_out.contains("codex / work"));
    assert!(!filtered_out.contains("claude / personal"));

    let rename = bin_command(&temp)
        .args(["account", "rename", "codex", "work", "office"])
        .output()
        .expect("rename");
    assert!(rename.status.success());

    let remove = bin_command(&temp)
        .args(["account", "remove", "codex", "office"])
        .output()
        .expect("remove");
    assert!(remove.status.success());

    let after = bin_command(&temp)
        .args(["account", "list", "--provider", "codex"])
        .output()
        .expect("list after remove");
    assert!(stdout_str(&after).contains("No account profiles configured."));
}

#[test]
fn account_validation_and_switch_reporting_are_clear() {
    let temp = TempDir::new("validation_switch");

    let bad_alias = bin_command(&temp)
        .args(["account", "add", "gemini", "bad/alias"])
        .output()
        .expect("bad alias");
    assert!(!bad_alias.status.success());
    assert!(stderr_str(&bad_alias).contains("account validation error"));

    let secret_ref = bin_command(&temp)
        .args([
            "account",
            "add",
            "codex",
            "work",
            "--reference",
            "sk-secret-token",
        ])
        .output()
        .expect("secret ref");
    assert!(!secret_ref.status.success());
    assert!(stderr_str(&secret_ref).contains("not an API key or token"));

    let add = bin_command(&temp)
        .args(["account", "add", "antigravity", "main"])
        .output()
        .expect("add antigravity");
    assert!(add.status.success());

    let switch = bin_command(&temp)
        .args(["account", "switch", "antigravity", "main"])
        .output()
        .expect("switch antigravity");
    assert!(!switch.status.success());
    let switch_err = stderr_str(&switch);
    assert!(switch_err.contains("not supported natively"));
    assert!(switch_err.contains("/logout"));
}

#[test]
fn backup_export_dry_run_and_restore_work_safely() {
    let temp = TempDir::new("backup");
    let backup_file = temp.path().join("export/agentdeck-backup.toml");

    assert!(
        bin_command(&temp)
            .args(["config", "init"])
            .output()
            .expect("init")
            .status
            .success()
    );
    assert!(
        bin_command(&temp)
            .args(["account", "add", "claude", "work", "--label", "Work"])
            .output()
            .expect("add")
            .status
            .success()
    );

    let export = bin_command(&temp)
        .arg("backup")
        .arg("export")
        .arg(&backup_file)
        .output()
        .expect("export");
    assert!(export.status.success(), "stderr: {}", stderr_str(&export));
    assert!(stdout_str(&export).contains("config_included=true, accounts=1"));
    assert!(backup_file.is_file());

    // Mutate local state after export.
    assert!(
        bin_command(&temp)
            .args(["account", "remove", "claude", "work"])
            .output()
            .expect("remove")
            .status
            .success()
    );

    let dry_run = bin_command(&temp)
        .arg("backup")
        .arg("restore")
        .arg(&backup_file)
        .arg("--dry-run")
        .output()
        .expect("dry run");
    assert!(dry_run.status.success());
    assert!(stdout_str(&dry_run).contains("Dry run complete"));

    // Confirm dry-run did not restore the removed profile.
    let still_empty = bin_command(&temp)
        .args(["account", "list"])
        .output()
        .expect("list");
    assert!(stdout_str(&still_empty).contains("No account profiles configured."));

    let restore = bin_command(&temp)
        .arg("backup")
        .arg("restore")
        .arg(&backup_file)
        .output()
        .expect("restore");
    assert!(restore.status.success(), "stderr: {}", stderr_str(&restore));
    assert!(stdout_str(&restore).contains("Restored metadata (config_restored=true, accounts=1)"));

    let restored_list = bin_command(&temp)
        .args(["account", "list"])
        .output()
        .expect("list restored");
    assert!(stdout_str(&restored_list).contains("claude / work | label=Work"));
}

#[test]
fn account_env_points_supported_providers_at_isolated_profile_dirs() {
    let temp = TempDir::new("env");
    let data_profiles = temp.path().join("data").join("agentdeck").join("profiles");

    let add = bin_command(&temp)
        .args(["account", "add", "claude", "Work"])
        .output()
        .expect("add claude");
    assert!(add.status.success(), "stderr: {}", stderr_str(&add));
    assert!(stdout_str(&add).contains("agentdeck account env claude Work"));

    let env = bin_command(&temp)
        .args(["account", "env", "claude", "work", "--shell", "posix"])
        .output()
        .expect("env claude");
    assert!(env.status.success(), "stderr: {}", stderr_str(&env));
    let home = data_profiles.join("claude").join("work");
    assert_eq!(
        stdout_str(&env).trim(),
        format!("export CLAUDE_CONFIG_DIR='{}'", home.display())
    );
    assert!(home.is_dir());
    assert!(stderr_str(&env).contains("claude auth login"));

    fs::write(home.join("provider-state"), "x").expect("write provider state");
    let rename = bin_command(&temp)
        .args(["account", "rename", "claude", "work", "personal"])
        .output()
        .expect("rename claude");
    assert!(rename.status.success(), "stderr: {}", stderr_str(&rename));
    let new_home = data_profiles.join("claude").join("personal");
    assert!(new_home.join("provider-state").is_file());
    assert!(!home.exists());

    let remove = bin_command(&temp)
        .args(["account", "remove", "claude", "personal"])
        .output()
        .expect("remove claude");
    assert!(remove.status.success(), "stderr: {}", stderr_str(&remove));
    assert!(stdout_str(&remove).contains("Kept profile configuration directory"));
    assert!(new_home.join("provider-state").is_file());

    let add_gemini = bin_command(&temp)
        .args(["account", "add", "gemini", "main"])
        .output()
        .expect("add gemini");
    assert!(add_gemini.status.success());
    let env_gemini = bin_command(&temp)
        .args(["account", "env", "gemini", "main"])
        .output()
        .expect("env gemini");
    assert!(!env_gemini.status.success());
    assert!(stderr_str(&env_gemini).contains("not supported natively"));
}
