//! Opens Claude on the chosen account and, when a turn ends with usage over the
//! threshold, continues on another account.

use crate::conversation::{carry, valid_id, Conversation};
use crate::events::{self, Idle};
use crate::store::{now, root, write_atomic, Account, Config};
use crate::{args, claude, summary, terminal};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, SystemTime};

const POLL: Duration = Duration::from_millis(250);
/// Waits for the usage reading of the turn that just ended.
const SETTLE: Duration = Duration::from_millis(1500);
/// After this the user may already be typing: leave it for the next turn.
const LATE: Duration = Duration::from_secs(10);

struct RunDir(PathBuf);

impl RunDir {
    fn new() -> std::io::Result<RunDir> {
        let dir = root().join("run").join(format!("{}-{}", std::process::id(), now()));
        fs::create_dir_all(&dir)?;
        Ok(RunDir(dir))
    }
}

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The turn that just ended, if this is a good moment to switch.
fn turn_ended(run: &Path) -> Option<Idle> {
    let ended = fs::metadata(events::idle_file(run)).ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(ended).ok()?;
    if age < SETTLE || age > LATE {
        return None;
    }
    events::read_idle(run).filter(|idle| !idle.busy && valid_id(&idle.session) && idle.transcript.is_file())
}

/// Gets the conversation ready on the other account and returns the arguments
/// that open it there.
fn hand_over(run: &Path, talk: &Conversation, from: &Account, to: &Account, light: Option<&[String]>, cwd: &Path) -> Result<Vec<String>, String> {
    let _ = fs::remove_file(events::summary_file(run));
    if let Some(kept) = light {
        eprintln!("ccswap: summarizing the conversation on {}…", from.name);
        let saved = summary::write(from, &talk.id, kept, cwd)
            .and_then(|text| write_atomic(&events::summary_file(run), &text).map_err(|e| e.to_string()));
        match saved {
            Ok(()) => return Ok(vec![]),
            Err(e) => eprintln!("ccswap: no summary ({e}); carrying the full conversation."),
        }
    }
    carry(talk, &from.profile(), &to.profile()).map_err(|e| format!("couldn't carry the conversation: {e}"))?;
    Ok(vec!["--resume".into(), talk.id.clone()])
}

/// `ccswap switch`: continues a conversation of `from` on `to`.
pub fn switch(config: &Config, talk: &Conversation, from: &Account, to: &Account, light: bool, cwd: &Path) -> Result<i32, String> {
    let run = new_run()?;
    let args = if from.name == to.name {
        vec!["--resume".into(), talk.id.clone()]
    } else {
        hand_over(&run.0, talk, from, to, light.then_some(&[]), cwd)?
    };
    supervise(config, run, to.clone(), args, cwd)
}

fn new_run() -> Result<RunDir, String> {
    RunDir::new().map_err(|e| format!("couldn't create the run folder: {e}"))
}

pub fn run(config: &Config, account: Account, first: Vec<String>, cwd: &Path) -> Result<i32, String> {
    if args::passthrough(&first) {
        let status = claude::command(&account).args(&first).status().map_err(|e| e.to_string())?;
        return Ok(status.code().unwrap_or(1));
    }
    supervise(config, new_run()?, account, first, cwd)
}

fn supervise(config: &Config, run: RunDir, mut account: Account, first: Vec<String>, cwd: &Path) -> Result<i32, String> {
    let project = config.project(cwd);
    let light = project.is_some_and(|p| p.light);
    let mut auto = project.is_some();
    let own_settings = first.iter().any(|a| a == "--settings" || a.starts_with("--settings="));
    let kept = args::keep(&first).unwrap_or_else(|unknown| {
        if auto {
            eprintln!("ccswap: can't repeat {unknown} on another account; auto switch is off for this session.");
        }
        auto = false;
        vec![]
    });

    let settings = run.0.join("settings.json");
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    fs::write(&settings, events::settings(&exe).to_string()).map_err(|e| e.to_string())?;

    let guard = terminal::Guard::new();
    let mut args = first;
    loop {
        let mut command = claude::command(&account);
        command.env(events::RUN_VAR, &run.0).env(events::ACCOUNT_VAR, &account.name);
        if !own_settings {
            command.arg("--settings").arg(&settings);
        }
        let mut child =
            command.args(&args).spawn().map_err(|e| format!("couldn't run claude: {e}"))?;

        let (idle, next) = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                guard.restore(false);
                return Ok(status.code().unwrap_or(1));
            }
            let full = || account.usage().is_some_and(|u| u.peak(now()) >= config.threshold);
            if auto {
                if let Some(idle) = turn_ended(&run.0).filter(|_| full()) {
                    if let Some(next) = config.pick(Some(&account.name), Some(config.threshold)) {
                        break (idle, next.clone());
                    }
                }
            }
            sleep(POLL);
        };

        let clean = terminal::close(&mut child);
        guard.restore(!clean);
        let _ = fs::remove_file(events::idle_file(&run.0));

        let conversation = Conversation { id: idle.session, file: idle.transcript };
        let start = match hand_over(&run.0, &conversation, &account, &next, light.then_some(&kept[..]), cwd) {
            Ok(start) => {
                eprintln!("ccswap: {} reached {:.0}%; continuing on {}.", account.name, config.threshold, next.name);
                account = next;
                start
            }
            // The original conversation is untouched: go back to it.
            Err(e) => {
                eprintln!("ccswap: {e}; continuing on {}.", account.name);
                auto = false;
                vec!["--resume".into(), conversation.id]
            }
        };
        args = match &idle.mode {
            Some(mode) => args::with_mode(kept.clone(), mode),
            None => kept.clone(),
        };
        args.extend(start);
    }
}
