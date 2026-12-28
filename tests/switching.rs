use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Setup(PathBuf);

/// Two accounts, "a" and "b" ("a" wins ties), and a project.
fn setup(name: &str, auto: bool) -> Setup {
    let root = std::env::temp_dir().join(format!("ccswap-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for dir in ["a", "b", "home", "project"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let project = root.join("project");
    let config = serde_json::json!({
        "accounts": [{"name": "a", "dir": root.join("a")}, {"name": "b", "dir": root.join("b")}],
        "auto_projects": if auto { serde_json::json!([{"path": project, "light": name.starts_with("light")}]) } else { serde_json::json!([]) },
    });
    fs::write(root.join("home/config.json"), config.to_string()).unwrap();
    Setup(root)
}

impl Setup {
    fn run(&self, used: &str, tasks: &str, args: &[&str]) -> i32 {
        let exe = PathBuf::from(env!("CARGO_BIN_EXE_ccswap"));
        let fake = exe.with_file_name("examples").join(format!("fake_claude{}", std::env::consts::EXE_SUFFIX));
        Command::new(&exe)
            .args(args)
            .current_dir(self.0.join("project"))
            .env("CCSWAP_HOME", self.0.join("home"))
            .env("CCSWAP_CLAUDE", fake)
            .env("FAKE_CCSWAP", &exe)
            .env("FAKE_USED", used)
            .env("FAKE_TASKS", tasks)
            .env("FAKE_SUMMARY", if self.0.to_string_lossy().contains("light-ok") { "SUMMARY-X" } else { "" })
            .stdin(Stdio::null())
            .status()
            .unwrap()
            .code()
            .unwrap()
    }

    fn args(&self, account: &str) -> String {
        fs::read_to_string(self.0.join(account).join("args.txt")).unwrap_or_default()
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn over_the_threshold_continues_the_conversation_on_the_other_account() {
    let s = setup("over", true);
    assert_eq!(s.run("91", "", &["--model", "opus", "do something"]), 7);
    let args = s.args("b");
    assert!(args.contains("--model\nopus\n--permission-mode\nplan\n--resume\n5684f18b"), "{args}");
    assert!(!args.contains("do something"), "{args}");
    assert!(fs::read_dir(s.0.join("home/run")).unwrap().next().is_none(), "run folder left behind");
}

#[test]
fn light_starts_a_new_conversation_from_the_summary() {
    let s = setup("light-ok", true);
    assert_eq!(s.run("91", "", &["--model", "opus"]), 8);
    assert!(s.args("a").contains("--fork-session"), "{}", s.args("a"));
    let args = s.args("b");
    assert!(args.contains("--model\nopus") && !args.contains("--resume"), "{args}");
    let start = fs::read_to_string(s.0.join("b/start.txt")).unwrap();
    assert!(start.contains("additionalContext") && start.contains("SUMMARY-X"), "{start}");
}

#[test]
fn light_falls_back_to_the_whole_conversation() {
    let s = setup("light-fails", true);
    assert_eq!(s.run("91", "", &[]), 7);
    assert!(s.args("b").contains("--resume"));
    assert_eq!(fs::read_to_string(s.0.join("b/start.txt")).unwrap(), "");
}

/// Claude stays on account "a" until it exits by itself. One test per case, so
/// they run in parallel: each one really waits for the switch not to happen.
fn assert_stays(s: Setup, used: &str, tasks: &str, args: &[&str]) {
    assert_eq!(s.run(used, tasks, args), 3);
    assert_eq!(s.args("b"), "");
}

#[test]
fn stays_under_the_threshold() {
    assert_stays(setup("under", true), "89", "", &[]);
}

#[test]
fn stays_when_the_project_did_not_opt_in() {
    assert_stays(setup("off", false), "99", "", &[]);
}

#[test]
fn stays_while_background_tasks_run() {
    assert_stays(setup("tasks", true), "99", r#"{"id":"1"}"#, &[]);
}

#[test]
fn stays_when_an_option_cannot_be_repeated() {
    assert_stays(setup("unknown", true), "99", "", &["--new-restriction"]);
}

#[test]
fn stays_when_the_other_account_is_full() {
    let s = setup("full", true);
    fs::create_dir_all(s.0.join("home/usage")).unwrap();
    fs::write(s.0.join("home/usage/b.json"), r#"{"five_hour":{"used":95.0,"resets_at":99999999999}}"#).unwrap();
    assert_stays(s, "99", "", &[]);
}
