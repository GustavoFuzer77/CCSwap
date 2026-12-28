//! A fake `claude` for the tests: saves the conversation, notifies ccswap the
//! way the real one would, and waits to be closed.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn call(args: &[&str], input: String) {
    let mut child =
        Command::new(std::env::var("FAKE_CCSWAP").unwrap()).args(args).stdin(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let profile = PathBuf::from(std::env::var("CLAUDE_CONFIG_DIR").unwrap());
    let id = "5684f18b-deff-4b4e-848d-0d0477144a7b";
    let file = profile.join("projects/p").join(format!("{id}.jsonl"));
    std::fs::write(profile.join("args.txt"), args.join("\n")).unwrap();
    if args.iter().any(|a| a == "-p") {
        // The summary request: comes through stdin and leaves nothing in the account.
        assert!(std::env::var("CCSWAP_RUN").is_err() && std::io::read_to_string(std::io::stdin()).unwrap().contains("summary"));
        let summary = std::env::var("FAKE_SUMMARY").unwrap_or_default();
        print!("{summary}");
        std::process::exit(summary.is_empty() as i32);
    }
    let start = Command::new(std::env::var("FAKE_CCSWAP").unwrap())
        .args(["__hook", "start"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child.stdin.take().unwrap().write_all(br#"{"source":"startup"}"#)?;
            child.wait_with_output()
        })
        .unwrap();
    std::fs::write(profile.join("start.txt"), &start.stdout).unwrap();
    if !start.stdout.is_empty() {
        std::process::exit(8); // started from the summary: nothing left to test
    }
    if args.iter().any(|a| a == "--resume") {
        // The conversation must already be here.
        std::process::exit(if file.is_file() { 7 } else { 1 });
    }
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "hi\n").unwrap();
    let used = std::env::var("FAKE_USED").unwrap();
    let limits = format!(r#"{{"five_hour":{{"used_percentage":{used},"resets_at":99999999999}}}}"#);
    call(&["__statusline"], format!(r#"{{"rate_limits":{limits}}}"#));
    let path = file.to_string_lossy().replace('\\', "/");
    let tasks = std::env::var("FAKE_TASKS").unwrap_or_default();
    call(
        &["__hook", "stop"],
        format!(r#"{{"session_id":"{id}","transcript_path":"{path}","permission_mode":"plan","background_tasks":[{tasks}]}}"#),
    );
    std::thread::sleep(std::time::Duration::from_secs(5));
    std::process::exit(3);
}
