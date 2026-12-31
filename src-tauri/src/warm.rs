//! What tools make from the code, such as installed packages and compiled files. A task's copy starts with those of the
//! project, so that it doesn't install and compile everything again. Once a task has been left alone for a day they go,
//! as they can take gigabytes for each task and can be made again.

use crate::engine::Engine;
use crate::util::{now_ms, real_path, run};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Folders a tool makes, with a file that has to be beside them to be sure of it. Those marked `true` can be used in
/// another place too: the tool itself looks what in them is out of date. The others hold their own path.
const MADE: [(&str, &[&str], bool); 8] = [
    ("node_modules", &["package.json"], true),
    ("target", &["Cargo.toml"], true),
    ("Pods", &["Podfile"], true),
    ("vendor", &["composer.json"], true),
    (".venv", &["pyproject.toml", "requirements.txt", "setup.py"], false),
    ("venv", &["pyproject.toml", "requirements.txt", "setup.py"], false),
    (".next", &["package.json"], false),
    (".build", &["Package.swift"], false),
];
pub const LEFT_ALONE_MS: u64 = 24 * 3_600_000;
const TRASH: &str = ".trash";

async fn top(at: &Path) -> Option<PathBuf> {
    let top = run("git", &["rev-parse", "--show-toplevel"], at).await.ok()?;
    real_path(Path::new(top.trim_end())).ok()
}

/// Those there are below `top`, as paths from there. Only what git ignores: anything else is somebody's work.
async fn made(top: &Path, movable: bool) -> Vec<PathBuf> {
    let list = run("git", &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"], top).await.unwrap_or_default();
    let ours = |p: &&Path| {
        let (at, Some(name)) = (top.join(p), p.file_name().and_then(|n| n.to_str())) else { return false };
        let known = MADE.iter().any(|(made, by, moves)| *made == name && (*moves || !movable) && by.iter().any(|f| at.with_file_name(f).is_file()));
        // Not a link: what that leads to is somewhere else.
        known && at.symlink_metadata().is_ok_and(|m| m.is_dir())
    };
    list.split('\0').map(|p| Path::new(p.trim_end_matches('/'))).filter(ours).map(Path::to_path_buf).collect()
}

/// Give a task's new copy the project's own. The disk keeps one copy of what stays the same, so this takes no space and
/// only a moment. Where the disk can't do that, nothing happens.
pub async fn up(repo: &Path, copy: &Path) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let (Some(from), Some(to)) = (top(repo).await, top(copy).await) else { return };
    for p in made(&from, true).await {
        let (from, to) = (from.join(&p), to.join(&p));
        // The task may start from a commit that has no such part, or that doesn't ignore it.
        let fits = to.parent().is_some_and(Path::is_dir) && to.symlink_metadata().is_err();
        if fits && run("git", &["check-ignore", "-q", "--", &format!("{}/", to.display())], copy).await.is_ok() {
            let _ = tokio::task::spawn_blocking(move || clone(&from, &to)).await;
        }
    }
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
    let old = |r: &crate::store::Run| !r.active() && !r.cold && r.worktree.is_some() && now_ms().saturating_sub(r.updated_at) > LEFT_ALONE_MS;
    for r in e.runs_where(old) {
        let Some(copy) = r.worktree.as_deref().and_then(|w| real_path(Path::new(w)).ok()).filter(|w| w.starts_with(&all) && *w != all) else { continue };
        // Only its own folder. Without git in it, git would answer for whatever is around it.
        if top(&copy).await.as_ref() != Some(&copy) {
            continue;
        }
        let found = made(&copy, false).await;
        // The user may be running something there, or go on with it right now.
        if found.is_empty() || e.term_is_open(&r.id) {
            continue;
        }
        let Ok(_held) = e.reserve(&r.id) else { continue };
        if std::fs::create_dir_all(&trash).is_err() {
            return;
        }
        // Moved away it is gone at once. Deleting thousands of files takes longer.
        let mut moved = false;
        for (n, p) in found.iter().enumerate() {
            moved |= std::fs::rename(copy.join(p), trash.join(format!("{}-{}-{n}", r.id, now_ms()))).is_ok();
        }
        if moved {
            e.update(&r.id, |r| r.cold = true);
        }
    }
    // Also what was left when the app quit in the middle of it.
    let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(trash)).await;
}
