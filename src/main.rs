mod args;
mod claude;
mod conversation;
mod events;
mod store;
mod summary;
mod supervisor;
mod terminal;

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use store::{now, valid_name, Account, Config, Project};

const HELP: &str = "\
ccswap — switch between your Claude Code accounts without losing the conversation

  ccswap [claude args]           open Claude on the account with the most room
  ccswap --account <name> [...]  open it on a specific account
  ccswap setup                   add accounts, one by one
  ccswap add <name> [options]    add an account and sign in
      --dir <folder>               use an existing account folder
      --default                    use Claude's default folder (~/.claude)
      --console                    billed by usage; never picked automatically
  ccswap login <name>            sign in to a signed-out slot
  ccswap remove <name>           remove a slot (keeps its folder)
  ccswap list                    accounts and usage
  ccswap auto on|light|off       auto switch in this project (default: off)
                                   on: carry the full conversation
                                   light: carry only a summary, much lighter
  ccswap switch [name] [--light] continue this folder's last conversation on another account
  ccswap sync <from> <to>        copy missing settings (never the login)
  ccswap -- [claude args]        pass everything to claude";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(args).unwrap_or_else(|e| {
        eprintln!("ccswap: {e}");
        1
    });
    std::process::exit(code);
}

fn cwd() -> Result<PathBuf, String> {
    std::env::current_dir().map_err(|e| e.to_string())
}

fn run(mut args: Vec<String>) -> Result<i32, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["__statusline"] => events::statusline()?,
        ["__hook", event] => events::hook(event)?,
        ["help"] | ["--help"] | ["-h"] => println!("{HELP}"),
        ["setup"] => setup()?,
        ["add", name, options @ ..] => add(name, options)?,
        ["login", name] => {
            let config = Config::load()?;
            sign_in(&config, config.account(name)?)?;
        }
        ["remove", name] => {
            let mut config = Config::load()?;
            let profile = config.account(name)?.profile();
            config.accounts.retain(|a| a.name != *name);
            config.save()?;
            println!("Removed {name}. Its folder is still at {}.", profile.display());
        }
        ["list"] => list(&Config::load()?),
        ["auto", state @ ("on" | "light" | "off")] => auto(state)?,
        ["switch", options @ ..] => {
            let names: Vec<&str> = options.iter().copied().filter(|o| *o != "--light").collect();
            if names.len() > 1 || names.iter().any(|n| n.starts_with('-')) {
                return Err("usage: ccswap switch [name] [--light]".into());
            }
            return switch(names.first().copied(), names.len() < options.len());
        }
        ["sync", from, to] => sync(from, to)?,
        ["add" | "login" | "remove" | "list" | "auto" | "sync" | "setup", ..] => {
            return Err("invalid usage; see `ccswap --help`".into())
        }
        _ => {
            let mut config = Config::load()?;
            let mut chosen = None;
            if args.first().is_some_and(|a| a == "--account") {
                let name = args.get(1).ok_or("missing name after --account")?;
                chosen = Some(config.account(name)?.clone());
                args.drain(..2);
            }
            if args.first().is_some_and(|a| a == "--") {
                args.remove(0);
            }
            if config.accounts.is_empty() {
                setup()?;
                config = Config::load()?;
            }
            let account = chosen
                .or_else(|| config.pick(None, None).cloned())
                .ok_or("no subscription account added; run `ccswap add <name>`")?;
            return supervisor::run(&config, account, args, &cwd()?);
        }
    }
    Ok(0)
}

fn ask(question: &str) -> Result<String, String> {
    print!("{question} ");
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(line.trim().to_string())
}

fn setup() -> Result<(), String> {
    if !std::io::stdin().is_terminal() {
        return Err("no accounts yet; run `ccswap add <name>`".into());
    }
    println!("Add your accounts, one per slot.");
    loop {
        let slot = Config::load()?.accounts.len() + 1;
        let name = ask(&format!("\nSlot {slot} — account name (Enter to finish):"))?;
        if name.is_empty() {
            return Ok(());
        }
        if let Err(e) = add(&name, &[]) {
            eprintln!("ccswap: {e}");
        }
    }
}

fn add(name: &str, options: &[&str]) -> Result<(), String> {
    if !valid_name(name) {
        return Err("names can only have letters, numbers, - and _ (up to 40)".into());
    }
    let mut config = Config::load()?;
    if config.accounts.iter().any(|a| a.name.eq_ignore_ascii_case(name)) {
        return Err(format!("there is already an account \"{name}\""));
    }
    let mut account = Account { name: name.into(), dir: Some(store::root().join("accounts").join(name)), paid: false };
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match *option {
            "--default" => account.dir = None,
            "--console" => account.paid = true,
            "--dir" => {
                let dir = options.next().ok_or("missing folder after --dir")?;
                account.dir = Some(std::path::absolute(dir).map_err(|e| e.to_string())?);
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }
    if let Some(dir) = &account.dir {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    }
    sign_in(&config, &account)?;
    config.accounts.push(account);
    config.save()?;
    println!("If this account has never been used in the terminal, open it once with `ccswap --account {name}` to get through Claude's welcome screens.");
    Ok(())
}

/// Makes sure the account is signed in, through Claude Code itself, and refuses
/// the same account in two slots, which would share one limit.
fn sign_in(config: &Config, account: &Account) -> Result<(), String> {
    let mut identity = claude::identity(account)?;
    if identity.is_none() {
        println!("Sign in to \"{}\". Check in the browser that it is the right account.", account.name);
        if !claude::login(account)? {
            return Err("sign-in was not completed".into());
        }
        identity = claude::identity(account)?;
    }
    let identity = identity.ok_or("sign-in was not completed")?;
    for other in config.accounts.iter().filter(|a| a.name != account.name) {
        if claude::identity(other)?.as_ref() == Some(&identity) {
            return Err(format!("this is the same account as slot \"{}\"", other.name));
        }
    }
    println!("{}: signed in as {}.", account.name, identity.0);
    Ok(())
}

fn list(config: &Config) {
    if config.accounts.is_empty() {
        println!("No accounts yet. Start with `ccswap setup`.");
    }
    for account in &config.accounts {
        let now = now();
        let usage = account.usage();
        let show = |label: &str, window: Option<&store::Window>| match window {
            Some(w) if w.resets_at.is_some_and(|at| at <= now) => format!("{label} reset"),
            Some(w) => format!("{label} {:.0}%", w.used),
            None => format!("{label} ?"),
        };
        let five = show("5h", usage.as_ref().and_then(|u| u.five_hour.as_ref()));
        let seven = show("7d", usage.as_ref().and_then(|u| u.seven_day.as_ref()));
        let paid = if account.paid { " · billed by usage" } else { "" };
        println!("{:<16} {five} · {seven}{paid}", account.name);
    }
    let state = match cwd().ok().and_then(|cwd| config.project(&cwd).map(|p| p.light)) {
        Some(true) => "on, with a summary",
        Some(false) => "on, with the full conversation",
        None => "off",
    };
    println!("\nAuto switch in this project: {state} (at {:.0}%)", config.threshold);
}

fn auto(state: &str) -> Result<(), String> {
    let mut config = Config::load()?;
    let cwd = cwd()?;
    config.auto_projects.retain(|p| p.path != cwd);
    if state != "off" {
        config.auto_projects.push(Project { path: cwd.clone(), light: state == "light" });
    }
    config.save()?;
    if state == "light" {
        println!("Auto switch is on in {}, carrying a summary.", cwd.display());
    } else if state == "on" {
        println!("Auto switch is on in {}, carrying the full conversation.", cwd.display());
        println!("Claude Code will ask before continuing it in the other account.");
    } else if config.project(&cwd).is_some() {
        println!("Auto switch is still on for a parent folder.");
    } else {
        println!("Auto switch is off in {}.", cwd.display());
    }
    Ok(())
}

fn switch(name: Option<&str>, light: bool) -> Result<i32, String> {
    let config = Config::load()?;
    let cwd = cwd()?;
    let (from, conversation) = config
        .accounts
        .iter()
        .filter_map(|a| conversation::latest(&a.profile(), &cwd).map(|(at, c)| (at, a, c)))
        .max_by_key(|(at, _, _)| *at)
        .map(|(_, a, c)| (a, c))
        .ok_or("no conversation from this folder in your accounts")?;
    let to = match name {
        Some(name) => config.account(name)?,
        None => config.pick(Some(&from.name), Some(config.threshold)).ok_or("no other account with room left")?,
    };
    println!("ccswap: {} → {}", from.name, to.name);
    supervisor::switch(&config, &conversation, from, to, light, &cwd)
}

/// Only what the user wrote, and only what the target is missing.
fn sync(from: &str, to: &str) -> Result<(), String> {
    let config = Config::load()?;
    let (from, to) = (config.account(from)?.profile(), config.account(to)?.profile());
    for item in ["settings.json", "CLAUDE.md", "keybindings.json"] {
        let (source, target) = (from.join(item), to.join(item));
        if !source.is_file() {
            continue;
        }
        if target.exists() {
            println!("{item}: already there, kept");
        } else {
            std::fs::copy(&source, &target).map_err(|e| format!("{item}: {e}"))?;
            println!("{item}: copied");
        }
    }
    Ok(())
}
