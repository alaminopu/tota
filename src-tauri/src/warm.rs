//! What tools make from the code, such as installed packages and compiled files. A task's copy starts with those of the
//! project, so that it doesn't install and compile everything again. Once a task has been left alone for a day they go,
//! as they can take gigabytes for each task and can be made again.

use crate::engine::Engine;
use crate::util::{now_ms, real_path, run};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Made {
    name: &'static str,
    /// One of these has to be beside it to be sure of it.
    by: &'static [&'static str],
    /// It works in another place too: the tool itself looks what in it is out of date. The others hold their own path.
    moves: bool,
    /// Only an install command brings it back. The others are made again by whatever builds the project.
    installed: bool,
}

const PYTHON: &[&str] = &["pyproject.toml", "requirements.txt", "setup.py"];
const MADE: [Made; 8] = [
    Made { name: "node_modules", by: &["package.json"], moves: true, installed: true },
    Made { name: "target", by: &["Cargo.toml"], moves: true, installed: false },
    Made { name: "Pods", by: &["Podfile"], moves: true, installed: true },
    Made { name: "vendor", by: &["composer.json"], moves: true, installed: true },
    Made { name: ".venv", by: PYTHON, moves: false, installed: true },
    Made { name: "venv", by: PYTHON, moves: false, installed: true },
    Made { name: ".next", by: &["package.json"], moves: false, installed: false },
    Made { name: ".build", by: &["Package.swift"], moves: false, installed: false },
];

/// What this folder is, by its name and what is beside it.
fn kind(at: &Path) -> Option<&'static Made> {
    let name = at.file_name()?.to_str()?;
    MADE.iter().find(|m| m.name == name && m.by.iter().any(|f| at.with_file_name(f).is_file()))
}

fn is_folder(at: &Path) -> bool {
    // Not a link: what that leads to is somewhere else.
    at.symlink_metadata().is_ok_and(|m| m.is_dir())
}

pub const LEFT_ALONE_MS: u64 = 24 * 3_600_000;
const TRASH: &str = ".trash";

async fn top(at: &Path) -> Option<PathBuf> {
    let top = run("git", &["rev-parse", "--show-toplevel"], at).await.ok()?;
    real_path(Path::new(top.trim_end())).ok()
}

/// Those there are below `top`, as paths from there. Only what git ignores: anything else is somebody's work.
async fn made(top: &Path) -> Vec<(PathBuf, &'static Made)> {
    let list = run("git", &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"], top).await.unwrap_or_default();
    let known = |p: &str| {
        let p = Path::new(p.trim_end_matches('/'));
        kind(&top.join(p)).filter(|_| is_folder(&top.join(p))).map(|m| (p.to_path_buf(), m))
    };
    list.split('\0').filter_map(known).collect()
}

/// The folders with installed packages in a copy.
pub async fn packages(copy: &Path) -> Vec<String> {
    let Some(top) = top(copy).await else { return vec![] };
    made(&top).await.into_iter().filter(|(_, m)| m.installed).map(|(p, _)| p.display().to_string()).collect()
}

/// Give a task's new copy the project's own. The disk keeps one copy of what stays the same, so this takes no space and
/// only a moment. Where the disk can't do that, nothing happens. Gives the folders with installed packages it got.
pub async fn up(repo: &Path, copy: &Path) -> Vec<String> {
    let mut got = vec![];
    if !cfg!(target_os = "macos") {
        return got;
    }
    let (Some(from), Some(to)) = (top(repo).await, top(copy).await) else { return got };
    for (p, m) in made(&from).await.into_iter().filter(|(_, m)| m.moves) {
        let (from, to) = (from.join(&p), to.join(&p));
        // The task may start from a commit that has no such part, or that doesn't ignore it.
        let fits = kind(&to).is_some() && to.symlink_metadata().is_err();
        if fits && run("git", &["check-ignore", "-q", "--", &format!("{}/", to.display())], copy).await.is_ok() {
            let done = tokio::task::spawn_blocking(move || clone(&from, &to)).await.unwrap_or(false);
            if done && m.installed {
                got.push(p.display().to_string());
            }
        }
    }
    got
}

#[cfg(target_os = "macos")]
fn clone(from: &Path, to: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes());
    let (Ok(a), Ok(b)) = (c(from), c(to)) else { return false };
    // `CLONE_NOFOLLOW` in <sys/clonefile.h>, which the libc crate leaves out.
    const NO_LINKS: u32 = 1;
    // SAFETY: both are strings that end with a zero and live until it returns.
    let done = unsafe { libc::clonefile(a.as_ptr(), b.as_ptr(), NO_LINKS) } == 0;
    if !done {
        // Half of it would be worse than none.
        let _ = std::fs::remove_dir_all(to);
    }
    done
}

#[cfg(not(target_os = "macos"))]
fn clone(_: &Path, _: &Path) -> bool {
    false
}

/// Free what tasks take that nobody has touched for a day. Going on with one makes it again.
pub async fn cool(e: &Arc<Engine>) {
    let Ok(all) = real_path(&e.paths.worktrees()) else { return };
    let trash = all.join(TRASH);
    let old = |r: &crate::store::Run| !r.active() && r.worktree.is_some() && now_ms().saturating_sub(r.updated_at) > LEFT_ALONE_MS;
    for r in e.runs_where(old) {
        let Some(copy) = r.worktree.as_deref().and_then(|w| real_path(Path::new(w)).ok()).filter(|w| w.starts_with(&all) && *w != all) else { continue };
        // Only its own folder. Without git in it, git would answer for whatever is around it.
        if top(&copy).await.as_ref() != Some(&copy) {
            continue;
        }
        let comes_back = |p: &Path, m: &Made| !m.installed || r.packages.iter().any(|had| Path::new(had) == p);
        let found: Vec<PathBuf> = made(&copy).await.into_iter().filter(|(p, m)| comes_back(p, m)).map(|(p, _)| p).collect();
        // The user may be running something there, or go on with it right now.
        let (false, Some(_shut), Ok(_held)) = (found.is_empty(), e.term_bar(&r.id), e.reserve(&r.id)) else { continue };
        if std::fs::create_dir_all(&trash).is_err() {
            return;
        }
        // Said first: if the app quits in the middle, going on with the task makes them all the same, and what is left
        // goes the next time.
        if !r.cold {
            e.update(&r.id, |r| r.cold = true);
        }
        // Moved away they are gone at once. Deleting thousands of files takes longer.
        for (n, p) in found.iter().enumerate() {
            let _ = std::fs::rename(copy.join(p), trash.join(format!("{}-{}-{n}", r.id, now_ms())));
        }
    }
    // Also what was left when the app quit in the middle of it.
    let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(trash)).await;
}
