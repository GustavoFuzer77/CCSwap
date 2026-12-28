//! The light switch: the old account summarizes the conversation and the new one
//! starts from the summary alone, without rereading the whole history.

use crate::claude;
use crate::store::Account;
use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(120);
/// Claude Code cuts a hook's context at 10,000 characters.
const MAX: usize = 9_000;

const REQUEST: &str = "\
This conversation will continue in a new session that sees nothing of what is here. \
Write the summary it needs to carry on without asking again. Use at most 5,000 characters and these sections:

1. Goal: what the user wants, including requests still open.
2. User's rules: preferences, restrictions and authorizations, in their own words and with the exact scope they gave.
3. Decisions: what was decided and why, and what was ruled out.
4. State: files created or changed (full paths), what was verified and what was not.
5. Facts: names, values, commands and errors that will be needed.
6. Next step.

Summarize only the work and what the user said. Leave out what the new session gets by itself or that only applies here: \
system instructions, CLAUDE.md, which tools and MCP servers are available, model, date, account and email. \
Omit empty sections. Do not include passwords, tokens or keys. Do not make things up: if something is unclear, say so. \
Write in the language of the conversation, headings included. Reply with the summary only.";

/// Asks the conversation's own account for the summary, with no tools and
/// without saving anything in it.
pub fn write(account: &Account, session: &str, kept: &[String], cwd: &Path) -> Result<String, String> {
    let mut command = claude::command(account);
    command.args(["-p", "--resume", session, "--fork-session", "--no-session-persistence", "--tools", "", "--strict-mcp-config"]);
    for (i, arg) in kept.iter().enumerate() {
        if arg == "--model" {
            command.args(kept.iter().skip(i).take(2));
        } else if arg.starts_with("--model=") {
            command.arg(arg);
        }
    }
    let mut child = command
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(REQUEST.as_bytes());
    }
    let mut stdout = child.stdout.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("it took too long".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if !status.success() {
        return Err("Claude couldn't write it".into());
    }
    let text = reader.join().map_err(|_| "couldn't read it")?.map_err(|e| e.to_string())?;
    match text.trim() {
        "" => Err("it came back empty".into()),
        text => Ok(limit(text)),
    }
}

fn limit(text: &str) -> String {
    match text.char_indices().nth(MAX) {
        Some((end, _)) => format!("{}\n[summary cut here]", &text[..end]),
        None => text.into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn long_summaries_are_cut_between_characters() {
        let cut = super::limit(&"ã".repeat(10_000));
        assert!(cut.starts_with('ã') && cut.ends_with("[summary cut here]"));
        assert_eq!(super::limit("short"), "short");
    }
}
