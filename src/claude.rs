//! The official, unmodified `claude`, pointed at one account's folder.

use crate::store::Account;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn executable() -> PathBuf {
    if let Some(path) = std::env::var_os("CCSWAP_CLAUDE") {
        return path.into();
    }
    // `Command` only finds `.exe` by itself; npm installs a `.cmd`.
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
        .unwrap_or_else(|| "claude".into())
}

pub fn command(account: &Account) -> Command {
    let mut command = Command::new(executable());
    match &account.dir {
        Some(dir) => command.env("CLAUDE_CONFIG_DIR", dir),
        None => command.env_remove("CLAUDE_CONFIG_DIR"),
    };
    // These would take precedence over the account's login.
    for name in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"] {
        command.env_remove(name);
    }
    command
}

/// The account's email and organization, if signed in.
pub fn identity(account: &Account) -> Result<Option<(String, String)>, String> {
    let output = command(account)
        .args(["auth", "status", "--json"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("couldn't run claude: {e}"))?;
    let status: Value =
        serde_json::from_slice(&output.stdout).map_err(|_| "unexpected answer from `claude auth status`".to_string())?;
    let text = |key: &str| status[key].as_str().unwrap_or_default().to_string();
    Ok((status["loggedIn"] == true).then(|| (text("email"), text("orgId"))))
}

pub fn login(account: &Account) -> Result<bool, String> {
    let mut command = command(account);
    command.args(["auth", "login"]);
    if account.paid {
        command.arg("--console");
    }
    command.status().map(|s| s.success()).map_err(|e| format!("couldn't run claude: {e}"))
}
