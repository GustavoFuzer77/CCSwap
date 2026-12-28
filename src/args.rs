//! Which `claude` arguments survive an account switch. An unknown one turns
//! auto switch off instead of silently disappearing: it may well be a safety
//! restriction.

const FLAGS: &[&str] = &[
    "--dangerously-skip-permissions",
    "--allow-dangerously-skip-permissions",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--verbose",
    "--chrome",
    "--no-chrome",
    "--ide",
];
const ONE: &[&str] = &[
    "--model",
    "--fallback-model",
    "--effort",
    "--permission-mode",
    "--append-system-prompt",
    "--system-prompt",
    "--agent",
    "--agents",
    "--setting-sources",
    "--plugin-dir",
];
const MANY: &[&str] = &[
    "--add-dir",
    "--allowedTools",
    "--allowed-tools",
    "--disallowedTools",
    "--disallowed-tools",
    "--tools",
    "--mcp-config",
];
/// These pick the first conversation; on a switch, `--resume` is ours.
const START: &[&str] = &["-c", "--continue", "--fork-session"];

/// The arguments to repeat when reopening, or the first one we can't repeat.
pub fn keep(args: &[String]) -> Result<Vec<String>, String> {
    let mut kept = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let (name, inline) = match arg.split_once('=') {
            Some((name, _)) if arg.starts_with("--") => (name, true),
            _ => (arg, false),
        };
        i += 1;
        if arg == "--" {
            break; // the rest is the initial prompt
        }
        if !arg.starts_with('-') || START.contains(&arg) {
            continue;
        }
        if matches!(name, "-r" | "--resume" | "--session-id") {
            if !inline && args.get(i).is_some_and(|v| !v.starts_with('-')) {
                i += 1;
            }
            continue;
        }
        let values = if inline || FLAGS.contains(&name) {
            0
        } else if ONE.contains(&name) {
            1
        } else if MANY.contains(&name) {
            args[i..].iter().take_while(|v| !v.starts_with('-')).count()
        } else {
            return Err(name.to_string());
        };
        if inline && !(ONE.contains(&name) || MANY.contains(&name)) {
            return Err(name.to_string());
        }
        let end = (i + values).min(args.len());
        kept.push(arg.to_string());
        kept.extend_from_slice(&args[i..end]);
        i = end;
    }
    Ok(kept)
}

/// Replaces the permission mode with the one in effect when the turn ended.
pub fn with_mode(mut args: Vec<String>, mode: &str) -> Vec<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--permission-mode" {
            args.drain(i..(i + 2).min(args.len()));
        } else if args[i].starts_with("--permission-mode=") {
            args.remove(i);
        } else if args[i] == "--dangerously-skip-permissions" {
            // Still available with Shift+Tab, but not turned back on by itself.
            args[i] = "--allow-dangerously-skip-permissions".into();
            i += 1;
        } else {
            i += 1;
        }
    }
    args.extend(["--permission-mode".into(), mode.into()]);
    args
}

/// Not an interactive session (`-p`, `claude mcp`, `--help`…): pass through.
pub fn passthrough(args: &[String]) -> bool {
    const COMMANDS: &[&str] = &[
        "agents", "auth", "auto-mode", "doctor", "install", "mcp", "plugin", "plugins", "setup-token", "ultrareview",
        "update", "upgrade",
    ];
    args.first().is_some_and(|a| COMMANDS.contains(&a.as_str()))
        || args
            .iter()
            .take_while(|a| *a != "--")
            .any(|a| matches!(a.as_str(), "-p" | "--print" | "-h" | "--help" | "-v" | "--version" | "--bg" | "--background"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn keeps_options_and_drops_prompt_and_conversation() {
        assert_eq!(keep(&v("--model opus hi --resume abc --verbose")).unwrap(), v("--model opus --verbose"));
        assert_eq!(keep(&v("-c --disallowedTools Bash Edit --model=x -- --prompt")).unwrap(), v("--disallowedTools Bash Edit --model=x"));
    }

    #[test]
    fn unknown_option_is_reported() {
        assert_eq!(keep(&v("--new-restriction x")), Err("--new-restriction".into()));
        assert_eq!(keep(&v("--settings x.json")), Err("--settings".into()));
    }

    #[test]
    fn mode_replaces_the_previous_one() {
        assert_eq!(with_mode(v("--permission-mode plan --verbose"), "default"), v("--verbose --permission-mode default"));
        assert_eq!(
            with_mode(v("--dangerously-skip-permissions"), "plan"),
            v("--allow-dangerously-skip-permissions --permission-mode plan")
        );
    }

    #[test]
    fn non_interactive_runs_pass_through() {
        assert!(passthrough(&v("-p hi")));
        assert!(passthrough(&v("mcp list")));
        assert!(!passthrough(&v("explain mcp")));
    }
}
