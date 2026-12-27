//! Worktrees, diffs and publishing. Every coding run gets its own worktree, so
//! the user's checkout is only touched when they choose "Apply".

use crate::util::{run, run_env, truncate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// Git tree hash of exactly what was reviewed. Publishing requires it to
    /// still match, so an approval can't cover edits made afterwards.
    pub tree: String,
    pub files: Vec<FileChange>,
    pub diff: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub path: String,
    pub name: String,
    pub exists: bool,
    pub is_git: bool,
    pub has_commits: bool,
    pub branch: Option<String>,
    pub remote_url: Option<String>,
    pub head_sha: Option<String>,
    pub changed_files: usize,
    pub agents_md: String,
}

async fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    run("git", args, cwd).await.map(|s| s.trim_end().to_string())
}

pub async fn inspect(path: &str) -> Workspace {
    let p = PathBuf::from(path);
    if path.is_empty() || !p.is_dir() {
        return Workspace {
            path: path.into(),
            name: base_name(&p),
            ..Default::default()
        };
    }
    let root = git(&p, &["rev-parse", "--show-toplevel"]).await.ok();
    let is_git = root.is_some();
    let root = root.map(PathBuf::from).unwrap_or(p);
    let (branch, sha, remote, status) = if is_git {
        tokio::join!(
            git(&root, &["symbolic-ref", "--short", "HEAD"]),
            git(&root, &["rev-parse", "--short", "HEAD"]),
            git(&root, &["remote", "get-url", "origin"]),
            git(&root, &["status", "--porcelain"]),
        )
    } else {
        let e = || Err(String::new());
        (e(), e(), e(), e())
    };
    Workspace {
        name: base_name(&root),
        exists: true,
        is_git,
        has_commits: sha.is_ok(),
        branch: branch.ok().or_else(|| is_git.then(|| "detached".into())),
        remote_url: remote.ok(),
        head_sha: sha.ok(),
        changed_files: status.map(|s| s.lines().count()).unwrap_or(0),
        agents_md: std::fs::read_to_string(root.join("AGENTS.md")).unwrap_or_default(),
        path: root.display().to_string(),
    }
}

pub fn base_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| p.display().to_string())
}

/// Snapshot the full state of a checkout (tracked, untracked, committed) as a
/// tree object using a throwaway index. The real index is not touched.
pub async fn snapshot_tree(cwd: &Path) -> Result<String, String> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let index = std::env::temp_dir().join(format!("tota-index-{}-{n}", std::process::id()));
    let index_s = index.display().to_string();
    let env = [("GIT_INDEX_FILE", index_s.as_str())];
    let result = async {
        run_env("git", &["read-tree", "HEAD"], cwd, &env, 60).await?;
        run_env("git", &["add", "-A", "--", "."], cwd, &env, 120).await?;
        run_env("git", &["write-tree"], cwd, &env, 60).await
    }
    .await;
    let _ = std::fs::remove_file(&index);
    result.map(|s| s.trim().to_string())
}

pub async fn changes(cwd: &Path, base: &str, sensitive: &[String]) -> Result<Changes, String> {
    let tree = snapshot_tree(cwd).await?;
    let common = ["--no-color", "--no-ext-diff", "--no-textconv", "-M"];
    let with = |extra: &[&'static str]| {
        let mut a = vec!["diff"];
        a.extend(common);
        a.extend(extra);
        a.push(base);
        a.push(&tree);
        a
    };
    let (num_args, name_args, diff_args) =
        (with(&["--numstat", "-z"]), with(&["--name-status", "-z"]), with(&[]));
    let (numstat, names, diff) = tokio::join!(
        run("git", &num_args, cwd),
        run("git", &name_args, cwd),
        run("git", &diff_args, cwd),
    );
    let mut files = parse_name_status(&names?);
    apply_numstat(&mut files, &numstat?);

    let mut warnings = vec![];
    let hits: Vec<&str> = files
        .iter()
        .filter(|f| sensitive.iter().any(|p| glob_match(p, &f.path)))
        .map(|f| f.path.as_str())
        .collect();
    if !hits.is_empty() {
        warnings.push(format!("Touches sensitive paths: {}", hits.join(", ")));
    }
    let secrets: Vec<&str> = files
        .iter()
        .filter(|f| f.status != "D" && looks_secret(&f.path))
        .map(|f| f.path.as_str())
        .collect();
    if !secrets.is_empty() {
        warnings.push(format!("May contain credentials: {}", secrets.join(", ")));
    }
    let total: u64 = files.iter().map(|f| f.additions + f.deletions).sum();
    if total > 400 {
        warnings.push(format!("Large change: {total} lines in {} files", files.len()));
    }
    Ok(Changes {
        tree,
        files,
        diff: truncate(&diff?, 600_000),
        warnings,
    })
}

fn parse_name_status(raw: &str) -> Vec<FileChange> {
    let mut out = vec![];
    let mut it = raw.split('\0').filter(|s| !s.is_empty());
    while let Some(status) = it.next() {
        let Some(mut path) = it.next() else { break };
        if status.starts_with('R') || status.starts_with('C') {
            path = it.next().unwrap_or(path);
        }
        out.push(FileChange {
            path: path.into(),
            status: status[..1].into(),
            ..Default::default()
        });
    }
    out
}

fn apply_numstat(files: &mut [FileChange], raw: &str) {
    let mut it = raw.split('\0');
    while let Some(rec) = it.next() {
        let cols: Vec<&str> = rec.splitn(3, '\t').collect();
        if cols.len() < 3 {
            continue;
        }
        // Renames have an empty path here, followed by old and new names.
        let path = if cols[2].is_empty() {
            it.next();
            it.next().unwrap_or("")
        } else {
            cols[2]
        };
        if let Some(f) = files.iter_mut().find(|f| f.path == path) {
            f.additions = cols[0].parse().unwrap_or(0);
            f.deletions = cols[1].parse().unwrap_or(0);
        }
    }
}

fn looks_secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    if name.ends_with(".example") || name.ends_with(".sample") {
        return false;
    }
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".pem")
        || name.ends_with(".key")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name == "credentials.json"
}

/// Small glob: `**` crosses directories, `*` stays within one. A pattern with
/// no slash matches a file or directory name at any depth.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    fn seg(p: &[u8], s: &[u8]) -> bool {
        match (p.first(), s.first()) {
            (None, None) => true,
            (Some(b'*'), _) => seg(&p[1..], s) || (!s.is_empty() && seg(p, &s[1..])),
            (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => seg(&p[1..], &s[1..]),
            _ => false,
        }
    }
    fn parts(p: &[&str], s: &[&str]) -> bool {
        match p.first() {
            None => s.is_empty(),
            Some(&"**") => (0..=s.len()).any(|i| parts(&p[1..], &s[i..])),
            Some(first) => {
                !s.is_empty() && seg(first.as_bytes(), s[0].as_bytes()) && parts(&p[1..], &s[1..])
            }
        }
    }
    let pattern = pattern.trim().trim_start_matches("./");
    if pattern.is_empty() {
        return false;
    }
    let s: Vec<&str> = path.split('/').collect();
    if !pattern.contains('/') {
        return s.iter().any(|x| seg(pattern.as_bytes(), x.as_bytes()));
    }
    let p: Vec<&str> = pattern.trim_end_matches('/').split('/').collect();
    parts(&p, &s)
}

pub struct NewWorktree {
    pub base_sha: String,
    pub base_branch: String,
    pub branch: String,
}

/// Create a branch and worktree for a run, optionally starting from the user's
/// uncommitted work (captured as a commit; their checkout is left as is).
pub async fn create_worktree(
    repo: &Path,
    dest: &Path,
    branch: &str,
    include_uncommitted: bool,
) -> Result<NewWorktree, String> {
    let head = git(repo, &["rev-parse", "HEAD"])
        .await
        .map_err(|_| "This repository has no commits yet. Make a first commit, then try again.")?;
    let base_branch = git(repo, &["symbolic-ref", "--short", "HEAD"])
        .await
        .unwrap_or_default();
    let mut base = head.clone();
    if include_uncommitted {
        let tree = snapshot_tree(repo).await?;
        if tree != git(repo, &["rev-parse", "HEAD^{tree}"]).await? {
            base = git(
                repo,
                &["commit-tree", &tree, "-p", &head, "-m", "Work in progress before Tota task"],
            )
            .await?;
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let dest_s = dest.display().to_string();
    git(repo, &["worktree", "add", "-b", branch, &dest_s, &base]).await?;
    Ok(NewWorktree {
        base_sha: base,
        base_branch,
        branch: branch.into(),
    })
}

pub async fn restore_worktree(repo: &Path, dest: &Path, branch: &str) -> Result<(), String> {
    let _ = git(repo, &["worktree", "prune"]).await;
    git(repo, &["worktree", "add", &dest.display().to_string(), branch])
        .await
        .map(|_| ())
}

pub async fn remove_worktree(repo: &Path, dest: &Path, branch: Option<&str>) -> Result<(), String> {
    if dest.exists() {
        git(repo, &["worktree", "remove", "--force", &dest.display().to_string()]).await?;
    }
    let _ = git(repo, &["worktree", "prune"]).await;
    if let Some(b) = branch.filter(|b| b.starts_with("tota/")) {
        let _ = git(repo, &["branch", "-D", b]).await;
    }
    Ok(())
}

pub const STALE: &str =
    "The changes are different from the ones you reviewed. Look over the updated diff and approve again.";

/// Apply the reviewed change to the user's checkout as uncommitted edits.
pub async fn apply_to(repo: &Path, worktree: &Path, base: &str, tree: &str) -> Result<(), String> {
    if snapshot_tree(worktree).await? != tree {
        return Err(STALE.into());
    }
    let patch = std::env::temp_dir().join(format!("tota-{}-{tree}.patch", std::process::id()));
    let patch_s = patch.display().to_string();
    let out = format!("--output={patch_s}");
    git(
        worktree,
        &["diff", "--binary", "--full-index", "--no-ext-diff", "--no-textconv", &out, base, tree],
    )
    .await?;
    let res = git(repo, &["apply", "--whitespace=nowarn", &patch_s]).await;
    let _ = std::fs::remove_file(&patch);
    res.map(|_| ()).map_err(|e| {
        format!("Your working tree has edits that conflict with this change, so nothing was applied.\n{e}")
    })
}

/// Commit exactly the reviewed tree on the run's branch.
pub async fn commit(worktree: &Path, tree: &str, title: &str, body: &str) -> Result<(), String> {
    if snapshot_tree(worktree).await? != tree {
        return Err(STALE.into());
    }
    if git(worktree, &["rev-parse", "HEAD^{tree}"]).await? != tree {
        git(worktree, &["add", "-A"]).await?;
        let mut args = vec!["commit", "-m", title];
        if !body.trim().is_empty() {
            args.extend(["-m", body]);
        }
        git(worktree, &args).await?;
        if git(worktree, &["rev-parse", "HEAD^{tree}"]).await? != tree {
            return Err(format!("A commit hook changed the files. {STALE}"));
        }
    }
    Ok(())
}

pub async fn push(worktree: &Path, branch: &str) -> Result<(), String> {
    run_env("git", &["push", "-u", "origin", branch], worktree, &[], 180)
        .await
        .map(|_| ())
}

/// `git push` reports its destination; a PR needs that base to exist remotely.
pub async fn remote_has_branch(repo: &Path, branch: &str) -> bool {
    !branch.is_empty()
        && git(repo, &["ls-remote", "--exit-code", "--heads", "origin", branch])
            .await
            .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob_match("migrations/**", "migrations/001.sql"));
        assert!(glob_match("**/migrations/**", "db/migrations/001.sql"));
        assert!(glob_match("**/auth/**", "auth/x.ts"));
        assert!(!glob_match("**/auth/**", "src/author/x.ts"));
        assert!(glob_match("*.pem", "certs/a.pem"));
        assert!(glob_match(".env*", "app/.env.local"));
        assert!(!glob_match("src/*.ts", "src/a/b.ts"));
        assert!(!glob_match("", "a"));
    }

    #[test]
    fn numstat_handles_renames() {
        let mut f = parse_name_status("R100\0old.txt\0new.txt\0M\0a b.txt\0");
        apply_numstat(&mut f, "1\t2\t\0old.txt\0new.txt\x003\t0\ta b.txt\0");
        assert_eq!((f[0].path.as_str(), f[0].additions, f[0].deletions), ("new.txt", 1, 2));
        assert_eq!((f[1].path.as_str(), f[1].additions), ("a b.txt", 3));
    }
}
