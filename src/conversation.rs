//! Carries a conversation from one account's folder to another's. The source is
//! never changed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub id: String,
    /// `projects/<project>/<id>.jsonl` in the source account.
    pub file: PathBuf,
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The name Claude Code gives the project's folder.
fn project_slug(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// The most recent conversation of `cwd` in this account.
pub fn latest(profile: &Path, cwd: &Path) -> Option<(SystemTime, Conversation)> {
    let slug = project_slug(cwd);
    // On Windows the drive letter may come in a different case.
    let project = fs::read_dir(profile.join("projects"))
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(&slug))?;
    fs::read_dir(project.path())
        .ok()?
        .flatten()
        .filter_map(|e| {
            let file = e.path();
            let id = file.file_name()?.to_str()?.strip_suffix(".jsonl")?.to_string();
            let modified = e.metadata().ok()?.modified().ok()?;
            valid_id(&id).then_some((modified, Conversation { id, file }))
        })
        .max_by_key(|(modified, _)| *modified)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy_tree(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

pub fn carry(conversation: &Conversation, from: &Path, to: &Path) -> io::Result<()> {
    let bad = || io::Error::new(io::ErrorKind::InvalidInput, "conversation is not where it was expected");
    if !valid_id(&conversation.id) {
        return Err(bad());
    }
    let project = conversation.file.parent().ok_or_else(bad)?;
    let target = to.join("projects").join(project.file_name().ok_or_else(bad)?);
    fs::create_dir_all(&target)?;

    let file = target.join(format!("{}.jsonl", conversation.id));
    let text = fs::read(&conversation.file)?;
    // If the copy there took a different path, back it up before replacing it.
    if fs::read(&file).is_ok_and(|old| !text.starts_with(&old)) {
        fs::copy(&file, file.with_extension(format!("jsonl.bak-{}", crate::store::now())))?;
    }
    let partial = file.with_extension("ccswap-tmp");
    fs::write(&partial, &text)?;
    fs::rename(&partial, &file)?;

    // Subagents and tool results; and the /rewind history.
    let extra = project.join(&conversation.id);
    if extra.is_dir() {
        copy_tree(&extra, &target.join(&conversation.id))?;
    }
    let history = from.join("file-history").join(&conversation.id);
    if history.is_dir() {
        copy_tree(&history, &to.join("file-history").join(&conversation.id))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "5684f18b-deff-4b4e-848d-0d0477144a7b";

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ccswap-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn carries_back_and_forth_and_backs_up_a_diverged_copy() {
        let root = temp("carry");
        let (a, b) = (root.join("a"), root.join("b"));
        let project = a.join("projects").join("C--x");
        fs::create_dir_all(project.join(ID).join("tool-results")).unwrap();
        fs::write(project.join(ID).join("tool-results/1.txt"), "r").unwrap();
        fs::write(project.join(format!("{ID}.jsonl")), "1\n").unwrap();

        let (_, found) = latest(&a, Path::new("c:\\x")).unwrap();
        assert_eq!(found.id, ID);
        carry(&found, &a, &b).unwrap();
        let there = b.join("projects/C--x");
        assert_eq!(fs::read_to_string(there.join(ID).join("tool-results/1.txt")).unwrap(), "r");

        let back = Conversation { id: ID.into(), file: there.join(format!("{ID}.jsonl")) };
        fs::write(&back.file, "1\n2\n").unwrap();
        carry(&back, &b, &a).unwrap();
        assert_eq!(fs::read_to_string(&found.file).unwrap(), "1\n2\n");
        let backups = |dir: &Path| {
            fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bak-")).count()
        };
        assert_eq!(backups(&project), 0);

        fs::write(&found.file, "1\nother\n").unwrap();
        carry(&back, &b, &a).unwrap();
        assert_eq!(backups(&project), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_ids_that_are_paths() {
        assert!(!valid_id("../x"));
        assert!(!valid_id(""));
    }
}
