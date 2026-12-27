//! Running a pull request's code while reviewing it.
//!
//! Other people wrote that code and nobody watches it run, so it gets less than
//! a task's own work does: a copy that shares nothing with the user's repository,
//! an empty home folder, and a sandbox in which the user's files, clipboard, keys
//! and other programs are out of reach. The internet and servers on this computer
//! are not. Only macOS has such a sandbox, so elsewhere reviews only read.

use std::path::{Path, PathBuf};

use crate::store::{Config, Paths};
use crate::util::{home_dir, real_path, run_env};

pub fn possible(cfg: &Config) -> bool {
    cfg!(target_os = "macos") && cfg.sandbox
}

/// The folders of one try-out. All of them go when the task stops.
pub struct Place {
    pub all: PathBuf,
    /// The pull request's files.
    pub app: PathBuf,
    home: PathBuf,
    tmp: PathBuf,
}

impl Place {
    pub fn of(paths: &Paths, run: &str) -> Self {
        // Resolve links, so paths match what the sandbox sees.
        let home = real_path(&paths.home).unwrap_or_else(|_| paths.home.clone());
        let all = home.join("tryouts").join(run);
        Place { app: all.join("app"), home: all.join("home"), tmp: all.join("tmp"), all }
    }

    /// All that the code gets to know about where it runs.
    pub fn env(&self) -> Vec<(String, String)> {
        let s = |p: &Path| p.display().to_string();
        let mut env: Vec<(String, String)> = [
            ("PATH", std::env::var("PATH").unwrap_or_default()),
            ("HOME", s(&self.home)),
            ("TMPDIR", s(&self.tmp)),
            // Chrome doesn't look at the one above.
            ("MAC_CHROMIUM_TMPDIR", s(&self.tmp)),
            ("LANG", "en_US.UTF-8".into()),
            ("SHELL", "/bin/bash".into()),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .to_vec();
        // These look for their versions in the home folder.
        for (name, dir) in [("RUSTUP_HOME", ".rustup"), ("VOLTA_HOME", ".volta"), ("PYENV_ROOT", ".pyenv"), ("RBENV_ROOT", ".rbenv")] {
            let dir = home_dir().join(dir);
            if dir.is_dir() {
                env.push((name.into(), s(&dir)));
            }
        }
        env
    }

    pub fn profile(&self, paths: &Paths) -> String {
        let home = home_dir();
        let real = |p: PathBuf| real_path(&p).unwrap_or(p);
        let q = |p: &Path| format!("(subpath \"{}\")", p.display().to_string().replace('\\', "\\\\").replace('"', "\\\""));
        let list = |v: &[PathBuf]| v.iter().map(|p| q(p)).collect::<Vec<_>>().join(" ");
        let mut hidden: Vec<PathBuf> =
            ["/Users", "/Volumes", "/private/tmp", "/private/var/folders", "/opt/homebrew/var", "/usr/local/var"].map(PathBuf::from).to_vec();
        hidden.push(real(home.clone()));
        // Compilers, runtimes and their package managers.
        let mut tools: Vec<PathBuf> = [
            ".bun/bin", ".rustup", ".cargo/bin", ".nvm", ".volta", ".fnm", ".asdf", ".pyenv", ".rbenv", ".rvm", ".sdkman", ".deno/bin", ".proto",
            ".local/bin", ".local/share/mise", ".local/share/fnm", ".local/share/pnpm", ".local/share/uv", ".nix-profile", "go/bin", "Library/pnpm",
            "miniforge3", "miniconda3", "anaconda3",
        ]
        .iter()
        .map(|d| real(home.join(d)))
        .collect();
        // A folder on the PATH holds programs, unless it is the home folder or one above it.
        let path = std::env::var_os("PATH").unwrap_or_default();
        tools.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()).map(real).filter(|p| !real(home.clone()).starts_with(p)));
        let mut secret = crate::engine::credentials(paths);
        secret.extend([".cargo/credentials", ".cargo/credentials.toml"].map(|f| home.join(f)));
        let all = q(&self.all);
        // Later rules win.
        format!(
            "(version 1)\n(allow default)\n\
             (deny file-write*)\n(allow file-write* {all} (subpath \"/dev\"))\n\
             (deny file-read-data {})\n(allow file-read-data {})\n(deny file-read-data {})\n(allow file-read-data {all})\n\
             (deny lsopen)\n(deny appleevent-send)\n(deny job-creation)\n(deny signal)\n(allow signal (target same-sandbox))\n\
             (deny mach-lookup (global-name \"com.apple.SecurityServer\") (global-name \"com.apple.securityd.xpc\") (global-name \"com.apple.pasteboard.1\") (global-name \"com.apple.coreservices.appleevents\"))\n\
             (deny network-outbound (remote unix-socket))\n(allow network-outbound (remote unix-socket {all}) (literal \"/private/var/run/mDNSResponder\"))\n",
            list(&hidden),
            list(&tools),
            list(&secret),
        )
    }

    /// Get commit `sha`, unless it is here already. Says whether it is new.
    pub async fn fill(&self, repo: &Path, sha: &str) -> Result<bool, String> {
        if self.app.join(".git").exists() {
            return Ok(false);
        }
        if sha.len() < 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("GitHub did not say which commit it is".into());
        }
        self.clear().await;
        for d in [&self.app, &self.home, &self.tmp] {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        if run_env("git", &["cat-file", "-e", &format!("{sha}^{{commit}}")], repo, &[], 30).await.is_err() {
            run_env("git", &["-c", "protocol.version=2", "fetch", "--quiet", "--no-tags", "--no-write-fetch-head", "origin", sha], repo, &[], 180).await?;
        }
        // The user's settings can name filters, which its .gitattributes could then run or decrypt with.
        let env = [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_LFS_SKIP_SMUDGE", "1")];
        let from = format!("file://{}", repo.display().to_string().replace('%', "%25"));
        let done = async {
            run_env("git", &["init", "--quiet", "--template="], &self.app, &env, 30).await?;
            run_env("git", &["-c", "protocol.version=2", "fetch", "--quiet", "--no-tags", "--depth", "1", &from, sha], &self.app, &env, 180).await?;
            run_env("git", &["checkout", "--quiet", "--detach", sha], &self.app, &env, 180).await
        }
        .await;
        if done.is_err() {
            self.clear().await;
        }
        done.map(|_| true)
    }

    pub async fn clear(&self) {
        let _ = tokio::fs::remove_dir_all(&self.all).await;
    }
}

/// What a crash left behind. Moved first, so a task that starts now is not hit.
pub fn clear_old(paths: &Paths) {
    let (now, old) = (paths.home.join("tryouts"), paths.home.join("tryouts-old"));
    let _ = std::fs::rename(&now, old.join(crate::util::now_ms().to_string())).or_else(|_| {
        std::fs::create_dir_all(&old)?;
        std::fs::rename(&now, old.join(crate::util::now_ms().to_string()))
    });
    if old.exists() {
        std::thread::spawn(move || std::fs::remove_dir_all(old));
    }
}
