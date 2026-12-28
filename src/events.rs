//! The inside half: Claude calls ccswap through the statusLine and hooks, and
//! these commands leave messages for the supervisor in the run folder.

use crate::store::{now, write_atomic, Config, Usage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const RUN_VAR: &str = "CCSWAP_RUN";
pub const ACCOUNT_VAR: &str = "CCSWAP_ACCOUNT";

/// Claude finished a turn and is waiting for the user.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Idle {
    pub session: String,
    pub transcript: PathBuf,
    pub mode: Option<String>,
    /// Background tasks are running; a switch would kill them.
    pub busy: bool,
}

pub fn idle_file(run: &Path) -> PathBuf {
    run.join("idle.json")
}

/// The summary the next conversation of this run starts from.
pub fn summary_file(run: &Path) -> PathBuf {
    run.join("summary.md")
}

pub fn read_idle(run: &Path) -> Option<Idle> {
    serde_json::from_str(&fs::read_to_string(idle_file(run)).ok()?).ok()
}

/// The settings that connect the session to ccswap, passed with `--settings`:
/// nothing is written to the user's own settings.
pub fn settings(exe: &Path) -> Value {
    let path = exe.to_string_lossy();
    let hook = |event: &str| json!([{"hooks": [{"type": "command", "command": path, "args": ["__hook", event], "timeout": 10}]}]);
    // The statusLine goes through a shell (Git Bash on Windows): forward slashes.
    let shell = path.replace('\\', "/");
    let shell = if shell.contains(' ') { format!("\"{shell}\"") } else { shell };
    json!({
        "statusLine": {"type": "command", "command": format!("{shell} __statusline")},
        "hooks": {
            "SessionStart": hook("start"),
            "UserPromptSubmit": hook("prompt"),
            "Stop": hook("stop"),
            "StopFailure": hook("stop"),
        }
    })
}

fn start_output(summary: &str) -> Value {
    json!({
        "systemMessage": format!("New conversation, starting from this summary by the previous account:\n\n{summary}"),
        "hookSpecificOutput": {
            "hookEventName": "SessionStart",
            "additionalContext": format!(
                "The user switched accounts and is continuing here work started in another session. You don't \
                 have the history, only the summary below, written by Claude in that session. It may have gaps: check \
                 files before changing them and, if unsure what was asked for or authorized, ask.\n\n{summary}"
            ),
        }
    })
}

fn input() -> Value {
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

pub fn statusline() -> Result<(), String> {
    let status = input();
    let Ok(name) = std::env::var(ACCOUNT_VAR) else { return Ok(()) };
    let config = Config::load()?;
    let account = config.account(&name)?;
    if let Some(usage) = Usage::from_status(&status) {
        account.save_usage(&usage).map_err(|e| e.to_string())?;
    }
    let model = status["model"]["display_name"].as_str().unwrap_or("Claude");
    let usage = account.usage().unwrap_or_default();
    let mut line = format!("⟳ {name} · {model}");
    for (label, window) in [("5h", &usage.five_hour), ("7d", &usage.seven_day)] {
        if let Some(w) = window.as_ref().filter(|w| w.resets_at.is_none_or(|at| at > now())) {
            line += &format!(" · {label} {:.0}%", w.used);
        }
    }
    if usage.peak(now()) >= config.threshold {
        let auto = std::env::current_dir().is_ok_and(|cwd| config.project(&cwd).is_some());
        line += if config.pick(Some(&name), Some(config.threshold)).is_none() {
            " · no other account free"
        } else if auto {
            " · switching after this turn"
        } else {
            " · exit and run `ccswap switch`"
        };
    }
    println!("{line}");
    Ok(())
}

pub fn hook(event: &str) -> Result<(), String> {
    let data = input();
    let Some(run) = std::env::var_os(RUN_VAR).map(PathBuf::from) else { return Ok(()) };
    if event == "start" {
        // Only for the new conversation: not after a /clear or /resume.
        if data["source"] == "startup" {
            if let Ok(summary) = fs::read_to_string(summary_file(&run)) {
                println!("{}", start_output(&summary));
            }
        }
        return Ok(());
    }
    if event == "prompt" {
        let _ = fs::remove_file(idle_file(&run));
        return Ok(());
    }
    let text = |key: &str| data[key].as_str().unwrap_or_default().to_string();
    let idle = Idle {
        session: text("session_id"),
        transcript: text("transcript_path").into(),
        mode: data["permission_mode"].as_str().map(String::from),
        busy: data["background_tasks"].as_array().is_some_and(|t| !t.is_empty()),
    };
    let text = serde_json::to_string(&idle).map_err(|e| e.to_string())?;
    write_atomic(&idle_file(&run), &text).map_err(|e| e.to_string())
}
