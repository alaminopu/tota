//! A terminal for each task, in the folder it works in. It belongs to the user and runs their own shell, with
//! everything they may do. The agent has no part in it: it neither sees nor uses it.

use crate::engine::Engine;
use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::Duration;

/// What is shown again when the user comes back to it.
const KEPT: usize = 400_000;
/// Output goes to the window in pieces of at most this, this often. A command that says more has to wait.
const PIECE: usize = 64 * 1024;
const EVERY: Duration = Duration::from_millis(12);

#[derive(Default)]
pub struct Terms(Mutex<HashMap<String, Term>>, AtomicU64);

struct Term {
    key: u64,
    /// It is in the task's own copy, not in the user's project.
    copy: bool,
    out: Arc<Out>,
    keys: mpsc::Sender<Vec<u8>>,
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

#[derive(Default)]
struct Out(Mutex<Said>, Condvar);

#[derive(Default)]
struct Said {
    /// Not sent to the window yet. Bytes, as a letter can come in two parts.
    fresh: Vec<u8>,
    kept: String,
    /// How many pieces went out.
    n: u64,
    ended: bool,
}

/// What the window needs to show a terminal. Pieces up to `n` are in `text`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub key: u64,
    pub text: String,
    pub n: u64,
    pub ended: bool,
    pub copy: bool,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { cols: cols.clamp(2, 1000), rows: rows.clamp(2, 1000), ..Default::default() }
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("The terminal could not be started: {e}")
}

fn shell(dir: &Path) -> CommandBuilder {
    // On a Mac and Linux the shell the user chose, as a login shell: an app does not get the settings of one.
    let mut c = if cfg!(windows) { CommandBuilder::new("powershell.exe") } else { CommandBuilder::new_default_prog() };
    if cfg!(windows) {
        c.arg("-NoLogo");
    }
    c.cwd(dir);
    c.env("TERM", "xterm-256color");
    c.env("COLORTERM", "truecolor");
    c.env("TERM_PROGRAM", "Tota");
    if cfg!(target_os = "macos") && ["LANG", "LC_ALL", "LC_CTYPE"].iter().all(|v| std::env::var_os(v).is_none()) {
        c.env("LANG", "en_US.UTF-8");
    }
    c
}

/// Takes the text off the front. A letter that is still incomplete stays, bytes that are no text are marked as such.
fn text_of(fresh: &mut Vec<u8>, all: bool) -> String {
    let end = fresh.len().min(PIECE);
    let mut good = end;
    // A letter has at most 4 bytes, so only the last 3 can be the start of one.
    for back in 1..=end.min(3) {
        let b = fresh[end - back];
        if b & 0xC0 != 0x80 {
            let whole = match b { 0xF0..=0xF7 => 4, 0xE0..=0xEF => 3, 0xC0..=0xDF => 2, _ => 1 };
            if whole > back && !(all && end == fresh.len()) {
                good = end - back;
            }
            break;
        }
    }
    let taken: Vec<u8> = fresh.drain(..good).collect();
    String::from_utf8_lossy(&taken).into_owned()
}

/// Forgets the oldest lines.
fn trim(kept: &mut String) {
    if kept.len() > KEPT {
        let at = kept.len() - KEPT * 3 / 4;
        let cut = kept.bytes().enumerate().skip(at).find(|(_, b)| *b == b'\n').map_or(kept.len(), |(i, _)| i + 1);
        kept.drain(..cut);
    }
}

impl Engine {
    /// The task's terminal, started if there is none. `again` starts a new one after the last has ended.
    pub fn term_open(self: &Arc<Self>, id: &str, cols: u16, rows: u16, again: bool) -> Result<Shown, String> {
        let r = self.get_run(id)?;
        if r.outcome.as_deref() == Some("discarded") {
            return Err("This task's changes were discarded, and its copy is gone.".into());
        }
        let mut terms = self.terms.0.lock().unwrap();
        if let Some(t) = terms.get(id) {
            let said = t.out.0.lock().unwrap();
            if !(again && said.ended) {
                let shown = Shown { key: t.key, text: said.kept.clone(), n: said.n, ended: said.ended, copy: t.copy };
                drop(said);
                t.resize(cols, rows);
                return Ok(shown);
            }
        }
        let copy = r.worktree.is_some();
        let dir = r.worktree.unwrap_or(r.workspace);
        if !Path::new(&dir).is_dir() {
            return Err("That folder no longer exists.".into());
        }
        let pair = native_pty_system().openpty(size(cols, rows)).map_err(failed)?;
        let child = pair.slave.spawn_command(shell(Path::new(&dir))).map_err(failed)?;
        // Or it would never hear that the shell has ended.
        drop(pair.slave);
        let key = self.terms.1.fetch_add(1, Ordering::Relaxed) + 1;
        let out = Arc::new(Out::default());
        let (keys, typed) = mpsc::channel::<Vec<u8>>();
        let (reader, writer) = (pair.master.try_clone_reader().map_err(failed)?, pair.master.take_writer().map_err(failed)?);
        let master = Arc::new(Mutex::new(Some(pair.master)));
        let term = Term { key, copy, out: out.clone(), keys, master: master.clone(), killer: child.clone_killer() };
        self.pass_keys(typed, writer);
        listen(reader, out.clone());
        wait(child, master, out.clone());
        self.show(id, key, out);
        terms.insert(id.into(), term);
        Ok(Shown { key, text: String::new(), n: 0, ended: false, copy })
    }

    /// In a thread of its own, as a program that doesn't read makes this wait.
    fn pass_keys(&self, typed: mpsc::Receiver<Vec<u8>>, mut to: Box<dyn Write + Send>) {
        std::thread::spawn(move || {
            while let Ok(k) = typed.recv() {
                if to.write_all(&k).and_then(|_| to.flush()).is_err() {
                    break;
                }
            }
        });
    }

    fn show(self: &Arc<Self>, id: &str, key: u64, out: Arc<Out>) {
        let (me, id) = (Arc::downgrade(self), id.to_string());
        std::thread::spawn(move || {
            loop {
                let mut said = out.1.wait_while(out.0.lock().unwrap(), |s| s.fresh.is_empty() && !s.ended).unwrap();
                let ended = said.ended;
                let text = text_of(&mut said.fresh, ended);
                said.kept.push_str(&text);
                trim(&mut said.kept);
                said.n += 1;
                let n = said.n;
                let last = ended && said.fresh.is_empty();
                drop(said);
                // There is room again.
                out.1.notify_all();
                let Some(me) = me.upgrade() else { break };
                me.emit("tota:term", json!({ "id": id, "key": key, "n": n, "text": text, "ended": last }));
                if last {
                    break;
                }
                drop(me);
                std::thread::sleep(EVERY);
            }
        });
    }

    pub fn term_write(&self, id: &str, key: u64, text: &str) -> Result<(), String> {
        let terms = self.terms.0.lock().unwrap();
        // What was typed for one that has ended is not for the next.
        if let Some(t) = terms.get(id).filter(|t| t.key == key) {
            let _ = t.keys.send(text.as_bytes().to_vec());
        }
        Ok(())
    }

    pub fn term_resize(&self, id: &str, cols: u16, rows: u16) {
        if let Some(t) = self.terms.0.lock().unwrap().get(id) {
            t.resize(cols, rows);
        }
    }

    /// End the task's terminal and what runs in it, before its folder goes.
    pub(crate) async fn term_close(&self, id: &str) {
        let Some(mut t) = self.terms.0.lock().unwrap().remove(id) else { return };
        let _ = t.killer.kill();
        for _ in 0..100 {
            if t.out.0.lock().unwrap().ended {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// When the app closes.
    pub(crate) fn close_terms(&self) {
        for (_, mut t) in self.terms.0.lock().unwrap().drain() {
            let _ = t.killer.kill();
        }
    }
}

impl Term {
    fn resize(&self, cols: u16, rows: u16) {
        if let Some(m) = self.master.lock().unwrap().as_ref() {
            let _ = m.resize(size(cols, rows));
        }
    }
}

fn listen(mut from: Box<dyn Read + Send>, out: Arc<Out>) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut said = out.1.wait_while(out.0.lock().unwrap(), |s| s.fresh.len() > PIECE && !s.ended).unwrap();
            // Something it left behind in the background may go on talking.
            if said.ended {
                break;
            }
            said.fresh.extend_from_slice(&buf[..n]);
            drop(said);
            out.1.notify_all();
        }
    });
}

fn wait(mut child: Box<dyn Child + Send + Sync>, master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>, out: Arc<Out>) {
    std::thread::spawn(move || {
        let _ = child.wait();
        // Its last words may still be on their way.
        std::thread::sleep(Duration::from_millis(150));
        out.0.lock().unwrap().ended = true;
        out.1.notify_all();
        // On Windows this is what ends the reading.
        master.lock().unwrap().take();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_in_two_parts_stays_one() {
        for word in ["é", "€", "🙂", "a🙂b€"] {
            let bytes = word.as_bytes();
            for cut in 0..=bytes.len() {
                let mut fresh = bytes[..cut].to_vec();
                let mut got = text_of(&mut fresh, false);
                assert!(fresh.len() < 4);
                fresh.extend_from_slice(&bytes[cut..]);
                got += &text_of(&mut fresh, false);
                assert_eq!((got.as_str(), fresh.len()), (word, 0), "cut at {cut}");
            }
        }
        // What is no text at all still gets through, and nothing is held back at the end.
        assert_eq!(text_of(&mut vec![b'a', 0x80, 0x80, 0x80, 0x80], false), "a\u{fffd}\u{fffd}\u{fffd}\u{fffd}");
        assert_eq!(text_of(&mut vec![b'a', 0xE2], true), "a\u{fffd}");
        let mut long = "€".repeat(PIECE).into_bytes();
        let mut all = String::new();
        while !long.is_empty() {
            all += &text_of(&mut long, true);
        }
        assert_eq!(all, "€".repeat(PIECE));
    }

    #[test]
    fn only_the_newest_lines_are_kept() {
        let mut kept = "héllo wörld\n".repeat(KEPT / 8);
        trim(&mut kept);
        assert!(kept.len() < KEPT && kept.starts_with("héllo") && kept.ends_with("wörld\n"));
        let mut short = "one\n".to_string();
        trim(&mut short);
        assert_eq!(short, "one\n");
    }
}
