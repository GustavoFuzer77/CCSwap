//! What ccswap keeps in `~/.ccswap`: the slots, the projects with auto switch
//! and each account's last usage reading. Never credentials: those stay with
//! Claude Code, in each account's folder.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_THRESHOLD: f64 = 90.0;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Account {
    pub name: String,
    /// `None`: Claude Code's default folder (`~/.claude`), used without setting
    /// `CLAUDE_CONFIG_DIR`.
    pub dir: Option<PathBuf>,
    /// Billed by usage (Console). Never picked automatically.
    #[serde(default)]
    pub paid: bool,
}

/// A project (and its subfolders) with auto switch.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub path: PathBuf,
    /// Carry only a summary instead of the full conversation.
    #[serde(default)]
    pub light: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_threshold")]
    pub threshold: f64,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub auto_projects: Vec<Project>,
}

fn default_threshold() -> f64 {
    DEFAULT_THRESHOLD
}

impl Default for Config {
    fn default() -> Self {
        Config { threshold: DEFAULT_THRESHOLD, accounts: vec![], auto_projects: vec![] }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Window {
    pub used: f64,
    /// Seconds since 1970.
    pub resets_at: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Usage {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
}

impl Usage {
    /// Reads the `rate_limits` Claude Code hands to the statusLine.
    pub fn from_status(status: &Value) -> Option<Usage> {
        let window = |name: &str| {
            let w = &status["rate_limits"][name];
            Some(Window {
                used: w["used_percentage"].as_f64()?,
                resets_at: w["resets_at"].as_f64().map(|at| at as u64),
            })
        };
        let usage = Usage { five_hour: window("five_hour"), seven_day: window("seven_day") };
        (usage != Usage::default()).then_some(usage)
    }

    /// The fullest window. One that has reset since the reading counts as 0.
    pub fn peak(&self, now: u64) -> f64 {
        [&self.five_hour, &self.seven_day]
            .into_iter()
            .flatten()
            .filter(|w| w.resets_at.is_none_or(|at| at > now))
            .map(|w| w.used)
            .fold(0.0, f64::max)
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).expect("home folder not found")
}

pub fn root() -> PathBuf {
    std::env::var_os("CCSWAP_HOME").map_or_else(|| home().join(".ccswap"), PathBuf::from)
}

/// Writes through a temporary file: readers never see half a file.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(".{}.tmp", std::process::id()));
    let partial = PathBuf::from(partial);
    fs::write(&partial, text)?;
    fs::rename(&partial, path).inspect_err(|_| {
        let _ = fs::remove_file(&partial);
    })
}

impl Config {
    pub fn load() -> Result<Config, String> {
        let path = root().join("config.json");
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("invalid {}: {e}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("couldn't read {}: {e}", path.display())),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&root().join("config.json"), &text).map_err(|e| format!("couldn't save the settings: {e}"))
    }

    pub fn account(&self, name: &str) -> Result<&Account, String> {
        self.accounts
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| format!("no account \"{name}\"; see `ccswap list`"))
    }

    /// The project that applies to `cwd`: the closest one.
    pub fn project(&self, cwd: &Path) -> Option<&Project> {
        self.auto_projects.iter().filter(|p| cwd.starts_with(&p.path)).max_by_key(|p| p.path.components().count())
    }

    /// The subscription account with the most room, other than `except`. With
    /// `below`, only those under it.
    pub fn pick(&self, except: Option<&str>, below: Option<f64>) -> Option<&Account> {
        let now = now();
        self.accounts
            .iter()
            .filter(|a| !a.paid && Some(a.name.as_str()) != except)
            .map(|a| (a, a.usage().map_or(0.0, |u| u.peak(now))))
            .filter(|(_, used)| below.is_none_or(|limit| *used < limit))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(a, _)| a)
    }
}

impl Account {
    /// Where this account's conversations live.
    pub fn profile(&self) -> PathBuf {
        self.dir.clone().unwrap_or_else(|| home().join(".claude"))
    }

    fn usage_file(&self) -> PathBuf {
        root().join("usage").join(format!("{}.json", self.name))
    }

    pub fn usage(&self) -> Option<Usage> {
        serde_json::from_str(&fs::read_to_string(self.usage_file()).ok()?).ok()
    }

    pub fn save_usage(&self, usage: &Usage) -> io::Result<()> {
        write_atomic(&self.usage_file(), &serde_json::to_string(usage)?)
    }
}

/// Names become folders and files.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn peak_takes_the_fullest_window_and_ignores_reset_ones() {
        let usage = Usage::from_status(&json!({"rate_limits": {
            "five_hour": {"used_percentage": 97.5, "resets_at": 100},
            "seven_day": {"used_percentage": 40, "resets_at": 900}
        }}))
        .unwrap();
        assert_eq!(usage.peak(50), 97.5);
        assert_eq!(usage.peak(100), 40.0);
        assert_eq!(usage.peak(900), 0.0);
    }

    #[test]
    fn status_without_limits_is_not_a_reading() {
        assert_eq!(Usage::from_status(&json!({"session_id": "x"})), None);
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        assert!(valid_name("work-2"));
        for bad in ["", "..", "a/b", "a\\b", "-x", "a b"] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn the_closest_project_wins_and_covers_subfolders_only() {
        let project = |path: &str, light| Project { path: path.into(), light };
        let config =
            Config { auto_projects: vec![project("/p/app/web", false), project("/p/app", true)], ..Default::default() };
        let light = |cwd: &str| config.project(Path::new(cwd)).map(|p| p.light);
        assert_eq!(light("/p/app/src"), Some(true));
        assert_eq!(light("/p/app/web/src"), Some(false));
        assert_eq!(light("/p/app2"), None);
    }
}
