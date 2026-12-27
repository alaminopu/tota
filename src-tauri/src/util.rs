use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Whether a time in milliseconds falls on today's date, where the user is.
pub fn is_today(ms: u64) -> bool {
    use chrono::{Local, TimeZone};
    Local.timestamp_millis_opt(ms as i64).single().is_some_and(|d| d.date_naive() == Local::now().date_naive())
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Cut a string to at most `max` bytes without splitting a character.
pub fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… (truncated)", &s[..end])
}

/// Apps opened from Finder or a desktop launcher get a minimal PATH, so `pi`
/// (a node script), `git` hooks and `gh` would not be found. Ask the user's
/// login shell for the real one. Must run before any thread is started.
pub fn init_path() {
    let mut parts: Vec<String> = vec![];
    #[cfg(unix)]
    if let Some(p) = login_shell_path() {
        parts.extend(p.split(':').map(str::to_string));
    }
    if let Ok(p) = std::env::var("PATH") {
        parts.extend(std::env::split_paths(&p).map(|p| p.display().to_string()));
    }
    #[cfg(unix)]
    {
        let home = home_dir();
        parts.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(String::from));
        for d in [".local/bin", ".bun/bin", ".cargo/bin"] {
            parts.push(home.join(d).display().to_string());
        }
    }
    let mut seen = std::collections::HashSet::new();
    parts.retain(|p| !p.is_empty() && seen.insert(p.clone()));
    if let Ok(joined) = std::env::join_paths(&parts) {
        // SAFETY: called at the top of `run()`, before other threads exist.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

#[cfg(unix)]
fn login_shell_path() -> Option<String> {
    let shell = std::env::var("SHELL").ok()?;
    let mut child = std::process::Command::new(shell)
        .args(["-lic", "printf '__TOTA__%s__TOTA__' \"$(printenv PATH)\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.split("__TOTA__").nth(1).map(str::to_string)
}

/// `Command::new`, minus two Windows surprises: a console window flashing up for
/// every child, and npm's `pi.cmd`, which can't take multi-line arguments. For
/// `pi` we start the script behind the shim with node instead.
pub fn command(bin: &str) -> Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = (bin == "pi").then(pi_script).flatten();
        let mut cmd = Command::new(if script.is_some() { "node" } else { bin });
        cmd.args(script).creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    Command::new(bin)
}

/// The script npm installed for `pi`, with links resolved.
fn pi_path() -> Option<PathBuf> {
    #[cfg(windows)]
    return pi_script();
    #[cfg(not(windows))]
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join("pi")).find(|p| p.is_file()).and_then(|p| real_path(&p).ok())
}

/// The folder with pi's own modules, when it was installed with npm.
pub fn pi_dist() -> Option<PathBuf> {
    pi_path()?.ancestors().find(|d| d.ends_with("dist") && d.join("index.js").is_file()).map(Path::to_path_buf)
}

/// Settings, extensions and MCP servers found in a folder would run outside the
/// sandbox and the approvals, and an agent can write them itself. Every pi that
/// Tota starts gets these.
pub const PI_ISOLATED: [&str; 2] = ["--no-approve", "--no-mcp"];

/// pi moved to a new npm package at version 1. Older ones get no updates and
/// don't know the options above. The version is read from pi's files when they
/// can be found, which is much faster than asking pi.
pub async fn pi_outdated() -> bool {
    let from_file = || {
        let file = pi_path()?.ancestors().map(|d| d.join("package.json")).find(|f| f.is_file())?;
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        v["name"].as_str().filter(|n| n.ends_with("/pi-coding-agent"))?;
        v["version"].as_str().map(str::to_string)
    };
    let version = match from_file() {
        Some(v) => v,
        None => run("pi", &["--version"], &home_dir()).await.unwrap_or_default(),
    };
    version.trim().trim_start_matches('v').starts_with("0.")
}

#[cfg(windows)]
fn pi_script() -> Option<PathBuf> {
    let dir = std::env::split_paths(&std::env::var_os("PATH")?).find(|d| d.join("pi.cmd").is_file())?.join("node_modules");
    ["@earendil-works/pi-coding-agent/dist/bundle/cli.js", "@mariozechner/pi-coding-agent/dist/cli.js"]
        .map(|p| dir.join(p))
        .into_iter()
        .find(|p| p.is_file())
}

/// Resolve links, without the `\\?\` prefix Windows adds and git rejects.
pub fn real_path(p: &Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(p)
}

/// Run a command and return stdout, or a readable error.
pub async fn run(bin: &str, args: &[&str], cwd: &Path) -> Result<String, String> {
    run_env(bin, args, cwd, &[], 120).await
}

pub async fn run_env(
    bin: &str,
    args: &[&str],
    cwd: &Path,
    envs: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<String, String> {
    run_input(bin, args, cwd, envs, timeout_secs, None).await
}

/// The same, with something for the command to read. Windows limits how long arguments can be.
pub async fn run_input(
    bin: &str,
    args: &[&str],
    cwd: &Path,
    envs: &[(&str, &str)],
    timeout_secs: u64,
    input: Option<&str>,
) -> Result<String, String> {
    let mut cmd = command(bin);
    cmd.args(args)
        .current_dir(cwd)
        .envs(envs.iter().copied())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let work = async {
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take();
        let write = async {
            if let (Some(mut pipe), Some(text)) = (stdin, input) {
                use tokio::io::AsyncWriteExt;
                // A command that stops early says why itself.
                let _ = pipe.write_all(text.as_bytes()).await;
            }
        };
        tokio::join!(child.wait_with_output(), write).0
    };
    let out = tokio::time::timeout(Duration::from_secs(timeout_secs), work)
        .await
        .map_err(|_| format!("`{bin}` timed out after {timeout_secs}s"))?
        .map_err(|e| format!("Could not run `{bin}`: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).to_string());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let std = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Err(match (err.is_empty(), std.is_empty()) {
        (false, _) => err,
        (true, false) => std,
        _ => format!("`{bin} {}` failed", args.first().unwrap_or(&"")),
    })
}

/// Write via a temp file and rename, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, contents: &str, private: bool) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not write {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    // Unique per write: several tasks may save the same file at once.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp{}-{n}", std::process::id()));
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = opts.open(&tmp).map_err(fail)?;
        f.write_all(contents.as_bytes()).map_err(fail)?;
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_writes_stay_whole() {
        let path = std::env::temp_dir().join(format!("tota-atomic-{}", std::process::id()));
        std::thread::scope(|s| {
            for i in 0..8 {
                let path = &path;
                s.spawn(move || (0..50).for_each(|_| write_atomic(path, &i.to_string().repeat(50_000), false).unwrap()));
            }
        });
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.len() == 50_000 && text.bytes().all(|b| b == text.as_bytes()[0]));
    }
}
