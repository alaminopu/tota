//! Worktrees, diffs and publishing. Every coding run gets its own worktree, so
//! the user's checkout is only touched when they choose "Apply".

use crate::util::{real_path, run, run_env, truncate};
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

/// A file as it is in a commit or tree.
pub async fn show(repo: &Path, tree: &str, path: &str) -> Result<String, String> {
    if tree.len() < 40 || !tree.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Those changes are no longer there. Look at them again.".into());
    }
    run("git", &["cat-file", "blob", &format!("{tree}:{path}")], repo).await.map_err(|_| "This file could not be read.".into())
}

/// A file on the main branch: the remote's as it was last fetched, or without a remote the one here. None: it isn't there.
/// Never from the folder or another branch, because a task can change those.
pub async fn on_main(repo: &Path, path: &str, most: usize) -> Result<Option<String>, String> {
    let (from, names): (_, &[&str]) = match git(repo, &["remote"]).await?.lines().any(|r| r == "origin") {
        true => ("refs/remotes/origin", &["HEAD", "main", "master"]),
        false => ("refs/heads", &["main", "master"]),
    };
    let all = git(repo, &["for-each-ref", "--format=%(refname) %(objectname)", from]).await?;
    let commit = |name: &&str| all.lines().find_map(|l| l.strip_prefix(&format!("{from}/{name} ")));
    let Some(commit) = names.iter().find_map(commit) else { return Ok(None) };
    let line = git(repo, &["ls-tree", "--full-tree", "-l", commit, "--", path]).await?;
    let Some(size) = line.split_whitespace().nth(3) else { return Ok(None) };
    // A folder or a submodule has no size.
    match size.parse::<usize>() {
        Ok(n) if n <= most => show(repo, commit, path).await.map(Some),
        Ok(_) => Err(format!("It is larger than {} KB.", most / 1000)),
        Err(_) => Err("It is not a file.".into()),
    }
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

fn throwaway() -> PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("tota-index-{}-{n}", std::process::id()))
}

/// Snapshot the full state of a checkout (tracked, untracked, committed) as a
/// tree object using a throwaway index. The real index is not touched.
/// `sandbox` is the macOS profile to use for a checkout an agent has edited:
/// filters and nested repositories can make git run commands.
pub async fn snapshot_tree(cwd: &Path, sandbox: Option<&Path>) -> Result<String, String> {
    let index = throwaway();
    let index_s = index.display().to_string();
    let env = [("GIT_INDEX_FILE", index_s.as_str())];
    let profile = sandbox.map(|p| p.display().to_string());
    let git = async |args: &[&str]| match &profile {
        Some(p) => {
            let mut all = vec!["-f", p.as_str(), "git", "-c", "core.fsmonitor=false"];
            all.extend(args);
            run_env("/usr/bin/sandbox-exec", &all, cwd, &env, 120).await
        }
        None => run_env("git", args, cwd, &env, 120).await,
    };
    let result = async {
        git(&["read-tree", "HEAD"]).await?;
        git(&["add", "-A", "--", "."]).await?;
        git(&["write-tree"]).await
    }
    .await;
    let _ = std::fs::remove_file(&index);
    result.map(|s| s.trim().to_string())
}

/// Refuse to run git in a worktree whose link to the repository was changed:
/// a substitute git folder could carry settings that run commands.
pub async fn verify_worktree(repo: &Path, worktree: &Path) -> Result<(), String> {
    let common = git(repo, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    let ok = (|| {
        let link = std::fs::read_to_string(worktree.join(".git")).ok()?;
        let dir = real_path(Path::new(link.trim().strip_prefix("gitdir:")?.trim())).ok()?;
        let common = real_path(Path::new(&common)).ok()?;
        let back = real_path(&dir.join(std::fs::read_to_string(dir.join("commondir")).ok()?.trim())).ok()?;
        (dir.parent()? == common.join("worktrees") && back == common).then_some(())
    })();
    ok.ok_or_else(|| "This task's link to your repository was changed, so Tota won't use its files. Discard the task and start again.".into())
}

/// Everything between `base` and `tree`, read from the user's own repository.
pub async fn changes(cwd: &Path, base: &str, tree: String, sensitive: &[String]) -> Result<Changes, String> {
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
            status: status.chars().take(1).collect(),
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

/// Does this text hold something that looks like a password, key or token?
/// Talking about them is fine; only values count.
pub fn has_credential(text: &str) -> bool {
    const PREFIXES: [(&str, usize); 21] = [
        ("ghp_", 30), ("gho_", 30), ("ghu_", 30), ("ghs_", 30), ("ghr_", 30), ("github_pat_", 30), ("glpat-", 20),
        ("xoxb-", 20), ("xoxp-", 20), ("xoxa-", 20), ("xoxe-", 20), ("xapp-", 20), ("sk-", 24), ("sk_live_", 20), ("rk_live_", 20),
        ("lin_api_", 20), ("npm_", 30), ("hf_", 30), ("AKIA", 20), ("ASIA", 20), ("AIza", 35),
    ];
    const NAMES: [&str; 7] = ["password", "passwd", "secret", "token", "api_key", "apikey", "access_key"];
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    // Random values have several digits. Names and placeholders rarely do.
    let random = |s: &str| s.bytes().filter(u8::is_ascii_digit).count() >= 3 && s.bytes().any(|b| b.is_ascii_alphabetic());
    // The value a text starts with, unless it goes on as code.
    let value = |s: &str| {
        let s = s.trim_start_matches([' ', '"', '\'', '`', '*']);
        let end = s.find(|c: char| !part(c) && !matches!(c, '+' | '/' | '=')).unwrap_or(s.len());
        end >= 16 && random(&s[..end]) && !s[end..].starts_with(['(', '['])
    };
    if text.contains("PRIVATE KEY-----") {
        return true;
    }
    let token = |w: &str| PREFIXES.iter().any(|(p, min)| w.starts_with(p) && w.len() >= *min && (random(w) || w.starts_with("A")));
    let jwt = |w: &str| w.starts_with("eyJ") && w.len() > 40 && w.trim_end_matches('.').matches('.').count() == 2;
    if text.split(|c| !part(c)).any(token) || text.split(|c| !part(c) && c != '.').any(jwt) {
        return true;
    }
    let assigned = text.char_indices().filter(|(_, c)| matches!(c, '=' | ':')).any(|(i, _)| {
        let before = text[..i].trim_end_matches([' ', '"', '\'', '`', '*']);
        let name = before.rsplit(|c| !part(c)).next().unwrap_or("").to_lowercase().replace('-', "_");
        NAMES.iter().any(|n| name.contains(n)) && value(&text[i + 1..])
    });
    let bearer = ["Bearer ", "bearer "].iter().any(|b| text.split(b).skip(1).any(value));
    // https://user:password@host
    let in_url = text.split("://").skip(1).any(|u| {
        let host = u.split(|c: char| c == '/' || c.is_whitespace()).next().unwrap_or("");
        let password = host.rsplit_once('@').and_then(|(who, _)| who.split_once(':')).map_or("", |(_, p)| p);
        password.len() >= 8 && password.bytes().any(|b| b.is_ascii_digit()) && !password.contains(['$', '{', '<'])
    });
    assigned || bearer || in_url
}

/// Small glob: `**` crosses directories, `*` stays within one. A pattern with
/// no slash matches a file or directory name at any depth.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    /// `any` stands for any number of things. Only the last one is tried again, so many of them take no longer.
    fn fits<A, B>(p: &[A], s: &[B], any: impl Fn(&A) -> bool, same: impl Fn(&A, &B) -> bool) -> bool {
        let (mut i, mut j, mut back) = (0, 0, None);
        while j < s.len() {
            if i < p.len() && any(&p[i]) {
                back = Some((i, j));
                i += 1;
            } else if i < p.len() && same(&p[i], &s[j]) {
                (i, j) = (i + 1, j + 1);
            } else if let Some((star, from)) = back {
                back = Some((star, from + 1));
                (i, j) = (star + 1, from + 1);
            } else {
                return false;
            }
        }
        p[i..].iter().all(any)
    }
    let seg = |p: &str, s: &str| fits(p.as_bytes(), s.as_bytes(), |a| *a == b'*', |a, b| a.eq_ignore_ascii_case(b));
    let pattern = pattern.trim().trim_start_matches("./").trim_matches('/');
    if pattern.is_empty() {
        return false;
    }
    let s: Vec<&str> = path.split('/').collect();
    if !pattern.contains('/') {
        return s.iter().any(|x| seg(pattern, x));
    }
    // Whoever names a folder means what is in it.
    let p: Vec<&str> = pattern.split('/').chain(["**"]).collect();
    fits(&p, &s, |a| *a == "**", |a, b| seg(a, b))
}

pub struct NewWorktree {
    /// The user's last commit.
    pub head_sha: String,
    /// What the task's own changes are measured from. Differs from `head_sha`
    /// when the user's uncommitted edits were included.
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
        let tree = snapshot_tree(repo, None).await?;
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
        head_sha: head,
        base_sha: base,
        base_branch,
        branch: branch.into(),
    })
}

/// The same, starting from commit `sha` at the tip of a branch on `origin`.
/// The user's own branches stay as they are.
pub async fn create_worktree_onto(repo: &Path, dest: &Path, branch: &str, remote: &str, sha: &str) -> Result<NewWorktree, String> {
    // A name of its own, because another task may be fetching too.
    let mark = format!("refs/{branch}");
    let spec = format!("+refs/heads/{remote}:{mark}");
    run_env("git", &["fetch", "--quiet", "--no-tags", "origin", &spec], repo, &[], 180)
        .await
        .map_err(|e| format!("The branch {remote} could not be fetched: {e}"))?;
    let tip = git(repo, &["rev-parse", &mark]).await;
    let _ = git(repo, &["update-ref", "-d", &mark]).await;
    if tip? != sha {
        return Err("Someone pushed another commit to the pull request meanwhile.".into());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    git(repo, &["worktree", "add", "-b", branch, &dest.display().to_string(), sha]).await?;
    Ok(NewWorktree { head_sha: sha.into(), base_sha: sha.into(), base_branch: remote.into(), branch: branch.into() })
}

pub async fn restore_worktree(repo: &Path, dest: &Path, branch: &str) -> Result<(), String> {
    let _ = git(repo, &["worktree", "prune"]).await;
    git(repo, &["worktree", "add", &dest.display().to_string(), branch])
        .await
        .map(|_| ())
}

pub async fn remove_worktree(repo: &Path, dest: &Path, branch: Option<&str>) -> Result<(), String> {
    if dest.exists() {
        if verify_worktree(repo, dest).await.is_ok() {
            git(repo, &["worktree", "remove", "--force", &dest.display().to_string()]).await?;
        } else {
            // git won't touch a worktree whose link is broken.
            std::fs::remove_dir_all(dest).map_err(|e| format!("Could not remove {}: {e}", dest.display()))?;
        }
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
pub async fn apply_to(repo: &Path, base: &str, tree: &str) -> Result<(), String> {
    let patch = std::env::temp_dir().join(format!("tota-{}-{tree}.patch", std::process::id()));
    let patch_s = patch.display().to_string();
    let out = format!("--output={patch_s}");
    git(repo, &["diff", "--binary", "--full-index", "--no-ext-diff", "--no-textconv", &out, base, tree]).await?;
    let res = git(repo, &["apply", "--whitespace=nowarn", &patch_s]).await;
    let _ = std::fs::remove_file(&patch);
    res.map(|_| ()).map_err(|e| {
        format!("Your working tree has edits that conflict with this change, so nothing was applied.\n{e}")
    })
}

/// One commit holding exactly the reviewed tree. Built from the tree rather
/// than the worktree, so nothing the agent does meanwhile can get in, and no
/// hook it may have edited runs.
pub async fn commit(repo: &Path, tree: &str, parents: &[&str], title: &str, body: &str) -> Result<String, String> {
    let mut args = vec!["commit-tree", tree, "-m", title];
    for p in parents {
        args.extend(["-p", p]);
    }
    if !body.is_empty() {
        args.extend(["-m", body]);
    }
    if git(repo, &["config", "--type=bool", "commit.gpgsign"]).await.is_ok_and(|v| v == "true") {
        args.push("-S");
    }
    git(repo, &args).await
}

/// Push exactly that commit.
pub async fn push(repo: &Path, commit: &str, branch: &str) -> Result<(), String> {
    let spec = format!("{commit}:refs/heads/{branch}");
    run_env("git", &["push", "origin", &spec], repo, &[], 180).await?;
    Ok(())
}

/// Push these pictures in a commit of their own, `1.png` and on, and give the commit. It is on no branch, so it
/// is in nobody's list or history, and starts no checks. Each has a name of its own, so none is ever replaced.
pub async fn push_pictures(repo: &Path, pictures: &[Vec<u8>]) -> Result<String, String> {
    let index = throwaway();
    let file = index.with_extension("png");
    let (index_s, file_s) = (index.display().to_string(), file.display().to_string());
    let env = [("GIT_INDEX_FILE", index_s.as_str())];
    let tree = async {
        for (n, bytes) in pictures.iter().enumerate() {
            std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
            let blob = git(repo, &["hash-object", "-w", "--no-filters", &file_s]).await?;
            run_env("git", &["update-index", "--add", "--cacheinfo", &format!("100644,{blob},{}.png", n + 1)], repo, &env, 60).await?;
        }
        run_env("git", &["write-tree"], repo, &env, 60).await
    }
    .await;
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_file(&index);
    let sha = commit(repo, tree?.trim(), &[], "Pictures for a pull request", "").await?;
    // The project's hooks are about its code.
    run_env("git", &["push", "--no-verify", "origin", &format!("{sha}:refs/tota/pictures/{sha}")], repo, &[], 180).await?;
    Ok(sha)
}

/// Take back what nothing shows, if the server lets us.
pub async fn drop_pictures(repo: &Path, sha: &str) {
    let _ = run_env("git", &["push", "--no-verify", "origin", "--delete", &format!("refs/tota/pictures/{sha}")], repo, &[], 60).await;
}

/// Bring the task's branch and index to the pushed commit, so git in its
/// worktree shows only what changed since. Files are left as they are.
pub async fn follow(repo: &Path, worktree: &Path, commit: &str, branch: &str) {
    let name = format!("refs/heads/{branch}");
    let _ = git(repo, &["update-ref", &name, commit]).await;
    if verify_worktree(repo, worktree).await.is_ok() {
        let _ = git(worktree, &["symbolic-ref", "HEAD", &name]).await;
        let _ = git(worktree, &["read-tree", commit]).await;
    }
}

pub async fn fetch_branch(repo: &Path, branch: &str) -> Result<(), String> {
    run_env("git", &["fetch", "--quiet", "origin", &format!("refs/heads/{branch}")], repo, &[], 120).await.map(|_| ())
}

/// Move the task's copy from the commit it has to `head`, which the remote's branch has now and `fetch_branch` got.
/// False if the remote is only behind. An error if either side has something the other would lose.
pub async fn move_onto(repo: &Path, worktree: &Path, own: &str, have: &str, head: &str) -> Result<bool, String> {
    if git(repo, &["merge-base", "--is-ancestor", head, have]).await.is_ok() {
        return Ok(false);
    }
    if git(repo, &["merge-base", "--is-ancestor", have, head]).await.is_err() {
        return Err("Someone rewrote the pull request's branch, so the task's copy no longer fits it.".into());
    }
    verify_worktree(repo, worktree).await?;
    if snapshot_tree(worktree, None).await? != tree_of(repo, have).await? {
        return Err("Someone pushed another commit to the pull request, and the task's copy has changes of its own.".into());
    }
    let _ = git(worktree, &["read-tree", have]).await;
    let _ = git(worktree, &["update-index", "-q", "--refresh"]).await;
    git(worktree, &["read-tree", "-m", "-u", have, head]).await?;
    follow(repo, worktree, head, own).await;
    Ok(true)
}

/// Whether `commit` has `other` among its ancestors, or is the same.
pub async fn contains(repo: &Path, commit: &str, other: &str) -> bool {
    git(repo, &["merge-base", "--is-ancestor", other, commit]).await.is_ok()
}

/// The newest commit of a branch on the remote, fetched.
pub async fn fetch_tip(repo: &Path, branch: &str) -> Result<String, String> {
    let name = format!("refs/heads/{branch}");
    let out = run_env("git", &["ls-remote", "origin", &name], repo, &[], 60).await?;
    let sha = out.split_whitespace().next().ok_or_else(|| format!("There is no `{branch}` on the remote."))?.to_string();
    fetch_branch(repo, branch).await?;
    Ok(sha)
}

/// What `mine` and `theirs` give together: the files, and which of them have conflicts. Changes nothing but adds objects.
pub async fn merged(repo: &Path, mine: &str, theirs: &str) -> Result<(String, Vec<String>), String> {
    let mut cmd = crate::util::command("git");
    cmd.args(["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", mine, theirs]).current_dir(repo).stdin(std::process::Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(std::time::Duration::from_secs(120), cmd.output()).await.map_err(|_| "Merging took too long.")?.map_err(|e| format!("Could not run git: {e}"))?;
    // 1 means that there are conflicts. Before 2.38 git can't do this at all.
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(format!("Git could not merge them. It has to be version 2.38 or newer. {}", crate::util::truncate(String::from_utf8_lossy(&out.stderr).trim(), 300)));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.split('\0').filter(|p| !p.is_empty());
    let tree = parts.next().filter(|t| t.len() >= 40 && t.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("Git gave no result for the merge.")?.to_string();
    Ok((tree, parts.map(String::from).collect()))
}

/// Give the task's copy the files of `tree`. Only if it still is what `have` holds. Its branch stays where it is.
pub async fn put_tree(repo: &Path, worktree: &Path, have: &str, tree: &str) -> Result<(), String> {
    verify_worktree(repo, worktree).await?;
    if snapshot_tree(worktree, None).await? != tree_of(repo, have).await? {
        return Err("The task's copy has changes that are not on the pull request.".into());
    }
    git(worktree, &["read-tree", have]).await?;
    let _ = git(worktree, &["update-index", "-q", "--refresh"]).await;
    git(worktree, &["read-tree", "-m", "-u", have, tree]).await.map(|_| ())
}

/// Which of these files still have the marks of a conflict.
pub async fn unsettled(repo: &Path, tree: &str, files: &[String]) -> Vec<String> {
    let mut left = vec![];
    for f in files {
        // Gone is settled too.
        let Ok(text) = git(repo, &["cat-file", "blob", &format!("{tree}:{f}")]).await else { continue };
        if text.lines().any(|l| l.starts_with("<<<<<<< ")) && text.lines().any(|l| l.starts_with(">>>>>>> ")) {
            left.push(f.clone());
        }
    }
    left
}

/// Where a new pull request goes, and what else would be in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub base: String,
    /// The user's own commits that are not on `base` yet, newest first.
    pub commits: Vec<String>,
}

/// `branch` if the remote has it, otherwise the remote's main branch. `from` is the commit the change builds on.
pub async fn target(repo: &Path, branch: &str, from: &str) -> Result<Target, String> {
    if git(repo, &["remote", "get-url", "origin"]).await.is_err() {
        return Err("This project has no remote called `origin`, so there is nowhere to open a pull request. Add one first, or use Apply.".into());
    }
    let named = format!("refs/heads/{branch}");
    let out = git(repo, &["ls-remote", "--symref", "origin", "HEAD", &named]).await?;
    let sha = |name: &str| out.lines().find_map(|l| l.split_once('\t').filter(|(sha, n)| *n == name && !sha.starts_with("ref:")).map(|(sha, _)| sha.to_string()));
    let main = || out.lines().find_map(|l| l.strip_prefix("ref: refs/heads/")?.strip_suffix("\tHEAD")).map(String::from);
    let (base, tip) = match sha(&named).filter(|_| !branch.is_empty()) {
        Some(tip) => (branch.to_string(), tip),
        None => main().zip(sha("HEAD")).ok_or("The project's remote has no main branch yet, so a pull request has no target. Push one first.")?,
    };
    if git(repo, &["cat-file", "-e", &format!("{tip}^{{commit}}")]).await.is_err() {
        // Only the commits. The user's own branches and what they last fetched stay as they are.
        run_env("git", &["fetch", "--no-tags", "--no-write-fetch-head", "--refmap=", "origin", &format!("refs/heads/{base}")], repo, &[], 180).await?;
    }
    let log = git(repo, &["log", "--format=%s", from, &format!("^{tip}")]).await?;
    Ok(Target { base, commits: log.lines().map(String::from).collect() })
}

pub async fn tree_of(repo: &Path, commit: &str) -> Result<String, String> {
    git(repo, &["rev-parse", &format!("{commit}^{{tree}}")]).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[tokio::test]
    async fn a_merge_names_what_conflicts_and_what_is_left() {
        let repo = std::env::temp_dir().join(format!("tota-merge-{}", std::process::id()));
        std::fs::create_dir_all(&repo).unwrap();
        let put = |f: &str, text: &str| std::fs::write(repo.join(f), text).unwrap();
        let save = async |m: &str| {
            git(&repo, &["add", "-A"]).await.unwrap();
            git(&repo, &["-c", "user.name=a", "-c", "user.email=a@b", "-c", "commit.gpgsign=false", "commit", "-qm", m]).await.unwrap();
            git(&repo, &["rev-parse", "HEAD"]).await.unwrap()
        };
        git(&repo, &["init", "-q"]).await.unwrap();
        put("a file é.txt", "one\n");
        put(" gap.txt", "one\n");
        put("gone.txt", "one\n");
        put("same.txt", "one\n");
        let base = save("base").await;
        put("a file é.txt", "mine\n");
        put(" gap.txt", "mine\n");
        put("gone.txt", "mine\n");
        let mine = save("mine").await;
        git(&repo, &["checkout", "-q", &base]).await.unwrap();
        put("same.txt", "theirs\n");
        let easy = save("easy").await;
        put("a file é.txt", "theirs\n");
        put(" gap.txt", "theirs\n");
        std::fs::remove_file(repo.join("gone.txt")).unwrap();
        let theirs = save("theirs").await;

        let (tree, files) = merged(&repo, &mine, &easy).await.unwrap();
        assert!(files.is_empty() && show(&repo, &tree, "same.txt").await.unwrap().starts_with("theirs"));
        let (tree, files) = merged(&repo, &mine, &theirs).await.unwrap();
        assert_eq!(files, [" gap.txt", "a file é.txt", "gone.txt"]);
        // A file that one side removed has no marks.
        assert_eq!(unsettled(&repo, &tree, &files).await, [" gap.txt", "a file é.txt"]);
        assert!(unsettled(&repo, &mine, &files).await.is_empty());
        assert!(merged(&repo, &mine, "nothing").await.is_err());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[tokio::test]
    async fn a_file_is_read_from_main_as_it_was_last_fetched() {
        let dir = std::env::temp_dir().join(format!("tota-main-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (there, here) = (dir.join("there"), dir.join("here"));
        std::fs::create_dir_all(&there).unwrap();
        let save = async |repo: &Path, text: &str| {
            std::fs::write(repo.join("f.txt"), text).unwrap();
            git(repo, &["add", "-A"]).await.unwrap();
            git(repo, &["-c", "user.name=a", "-c", "user.email=a@b", "-c", "commit.gpgsign=false", "commit", "-qm", "x"]).await.unwrap();
        };
        let read = async |repo: &Path| on_main(repo, "f.txt", 10).await.map(|t| t.map(|t| t.trim().to_string()));
        assert!(read(&there).await.is_err() || there.ancestors().any(|d| d.join(".git").exists()), "no repository is not the same as no file");
        git(&there, &["init", "-q", "-b", "main"]).await.unwrap();
        assert_eq!(read(&there).await, Ok(None));
        save(&there, "one").await;
        git(&dir, &["clone", "-q", "there", "here"]).await.unwrap();
        // Neither the folder, nor another branch, nor the main branch here.
        std::fs::write(here.join("f.txt"), "folder").unwrap();
        assert_eq!(read(&here).await, Ok(Some("one".into())));
        save(&here, "mine").await;
        git(&here, &["checkout", "-qb", "other"]).await.unwrap();
        save(&here, "branch").await;
        save(&there, "two").await;
        assert_eq!(read(&here).await, Ok(Some("one".into())), "nothing was fetched yet");
        git(&here, &["fetch", "-q"]).await.unwrap();
        assert_eq!(read(&here).await, Ok(Some("two".into())));
        // Git only knows which one is the main branch from a clone.
        git(&here, &["remote", "set-head", "origin", "-d"]).await.unwrap();
        assert_eq!(read(&here).await, Ok(Some("two".into())));
        git(&here, &["remote", "remove", "origin"]).await.unwrap();
        assert_eq!(read(&here).await, Ok(Some("mine".into())));
        save(&there, "far too long").await;
        assert!(read(&there).await.unwrap_err().contains("larger"));
        git(&there, &["rm", "-q", "f.txt"]).await.unwrap();
        std::fs::create_dir(there.join("f.txt")).unwrap();
        std::fs::write(there.join("f.txt/a"), "a").unwrap();
        git(&there, &["add", "-A"]).await.unwrap();
        git(&there, &["-c", "user.name=a", "-c", "user.email=a@b", "-c", "commit.gpgsign=false", "commit", "-qm", "x"]).await.unwrap();
        assert!(read(&there).await.unwrap_err().contains("not a file"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn credentials_in_text() {
        // Put together here, so scanners don't take these for real ones.
        let random = "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6";
        for bad in [
            format!("use ghp_{random} for it"),
            format!("`sk-ant-api03-{random}`"),
            format!("(xoxb-{random})"),
            format!("AKIA{}", "ABCDEFGHIJKLMNOP"),
            format!("DB_PASSWORD={random}"),
            format!("\"apiKey\": \"{random}\""),
            format!("**Token:** `{random}`"),
            format!("Authorization: Bearer {random}"),
            "postgres://app:hunter2222@db.internal/x".into(),
            "-----BEGIN RSA PRIVATE KEY-----".into(),
            format!("eyJ{random}.{random}.{random}"),
        ] {
            assert!(has_credential(&bad), "{bad}");
        }
        for fine in [
            "The token is read from process.env.GITHUB_TOKEN and starts with ghp_.",
            "`password = get_password_from_request(req)` is never checked. é",
            "API_KEY=your_api_key_goes_here",
            "postgres://postgres:postgres@localhost:5432/app",
            "Fixed in 3419914e8f1b2c3d4e5f60718293a4b5c6d7e8f9, see https://github.com/acme/app/pull/123",
            "token: src/auth/token.rs:120",
        ] {
            assert!(!has_credential(fine), "{fine}");
        }
    }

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

    #[test]
    fn protected_files_are_the_same_ones_everywhere() {
        let all: Vec<(String, String, bool)> = serde_json::from_str(include_str!("../../tests/patterns.json")).unwrap();
        for (pattern, path, hit) in all {
            assert_eq!(glob_match(&pattern, &path), hit, "{pattern} and {path}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..Default::default() })]

        /// Whoever names a folder means what is in it.
        #[test]
        fn what_is_in_a_protected_folder_is_protected(folder in "[a-z][a-z.]{0,3}(/[a-z]{1,4}){0,2}", inside in "[a-z]{1,4}(/[a-z.]{1,4}){0,2}", form in 0usize..4) {
            let pattern = [format!("{folder}/"), folder.clone(), format!("./{folder}/"), format!("{folder}/**")][form].clone();
            prop_assert!(glob_match(&pattern, &format!("{folder}/{inside}")), "{pattern} and {folder}/{inside}");
        }

        /// A pattern with many stars takes no longer than others.
        #[test]
        fn patterns_are_quick(p in "([ab]|\\*|\\*\\*/|/){0,24}", s in "[ab/]{0,40}") {
            let at = std::time::Instant::now();
            glob_match(&p, &s);
            prop_assert!(at.elapsed().as_millis() < 200, "{p} and {s}");
        }

        #[test]
        fn changes_are_read_whatever_git_says(raw in "([AMDR0-9é\\t]|\\x00|\\PC){0,40}") {
            let mut files = parse_name_status(&raw);
            apply_numstat(&mut files, &raw);
            has_credential(&raw);
        }
    }
}
