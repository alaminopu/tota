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
/// How far to look for the start of a line when old output is dropped.
const LINE: usize = 4096;

#[derive(Default)]
pub struct Terms(Mutex<HashMap<String, Term>>, AtomicU64, Mutex<HashMap<String, usize>>);

/// While this is held, the task gets no new terminal. Several can hold it, and the last one to let go opens it up.
pub(crate) struct Closed<'a>(&'a Engine, String);

impl<'a> Closed<'a> {
    fn new(e: &'a Engine, id: &str) -> Self {
        *e.terms.2.lock().unwrap().entry(id.into()).or_default() += 1;
        Self(e, id.into())
    }
}

impl Drop for Closed<'_> {
    fn drop(&mut self) {
        let mut held = self.0.terms.2.lock().unwrap();
        match held.get_mut(&self.1) {
            Some(n) if *n > 1 => *n -= 1,
            _ => _ = held.remove(&self.1),
        }
    }
}

struct Term {
    key: u64,
    /// It is in the task's own copy, not in the user's project.
    copy: bool,
    out: Arc<Out>,
    keys: mpsc::Sender<Vec<u8>>,
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// The shell, after the ones before it in this task: what they left in the background may still run.
    shells: Vec<u32>,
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

/// A Windows console starts by asking where the cursor is, and does nothing until it knows. The window may not be there
/// to answer, so this does, and takes the question out.
const WHERE: &str = "\x1b[6n";
const AT_THE_TOP: &str = "\x1b[1;1R";

fn take_question(text: &mut String) -> bool {
    let at = text.find(WHERE);
    if let Some(at) = at {
        text.replace_range(at..at + WHERE.len(), "");
    }
    at.is_some()
}

/// Forgets the oldest lines.
fn trim(kept: &mut String) {
    if kept.len() > KEPT {
        let at = kept.len() - KEPT * 3 / 4;
        let cut = kept.bytes().enumerate().skip(at).take(LINE).find(|(_, b)| *b == b'\n').map(|(i, _)| i + 1);
        // A very long line is cut in the middle, or nothing would be left of it.
        let cut = cut.unwrap_or_else(|| (at..).find(|i| kept.is_char_boundary(*i)).unwrap_or(kept.len()));
        kept.drain(..cut);
    }
}

impl Engine {
    /// The task's terminal, started if there is none. `again` starts a new one after the last has ended.
    pub fn term_open(self: &Arc<Self>, id: &str, cols: u16, rows: u16, again: bool) -> Result<Shown, String> {
        // Held throughout, so the task can't be deleted in between.
        let mut terms = self.terms.0.lock().unwrap();
        if self.terms.2.lock().unwrap().contains_key(id) {
            return Err("This task's folder is being cleaned up. Try again in a moment.".into());
        }
        let r = self.get_run(id)?;
        if r.outcome.as_deref() == Some("discarded") {
            return Err("This task's changes were discarded, and its copy is gone.".into());
        }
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
        let mut shells = terms.get(id).map(|t| t.shells.clone()).unwrap_or_default();
        shells.extend(child.process_id());
        let term = Term { key, copy, shells, out: out.clone(), keys: keys.clone(), master: master.clone(), killer: child.clone_killer() };
        self.pass_keys(typed, writer);
        listen(reader, out.clone());
        wait(child, master, out.clone());
        self.show(id, key, out, Some(keys).filter(|_| cfg!(windows)));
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

    fn show(self: &Arc<Self>, id: &str, key: u64, out: Arc<Out>, mut asks: Option<mpsc::Sender<Vec<u8>>>) {
        let (me, id) = (Arc::downgrade(self), id.to_string());
        std::thread::spawn(move || {
            // The start of a letter whose rest has not come yet.
            let mut part = 0;
            loop {
                let mut said = out.1.wait_while(out.0.lock().unwrap(), |s| s.fresh.len() <= part && !s.ended).unwrap();
                let ended = said.ended;
                let mut text = text_of(&mut said.fresh, ended);
                if asks.is_some() && take_question(&mut text) {
                    let _ = asks.take().map(|k| k.send(AT_THE_TOP.into()));
                }
                if text.is_empty() && !ended {
                    part = said.fresh.len();
                    continue;
                }
                part = 0;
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

    /// Keep the task from getting a terminal, unless something still runs in the one it has, also in the background.
    pub(crate) fn term_bar(&self, id: &str) -> Option<Closed<'_>> {
        let terms = self.terms.0.lock().unwrap();
        if terms.get(id).is_some_and(|t| !t.has_ended() || t.shells.iter().any(|s| !left_of(*s, true).is_empty())) {
            return None;
        }
        Some(Closed::new(self, id))
    }

    /// End the task's terminal and what runs in it, before its folder goes.
    pub(crate) async fn term_close(&self, id: &str) -> Closed<'_> {
        let (term, closed) = {
            let mut terms = self.terms.0.lock().unwrap();
            (terms.remove(id), Closed::new(self, id))
        };
        let Some(mut t) = term else { return closed };
        t.hang_up();
        for i in 0..100 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            // It had a moment to end by itself.
            if i >= 10 && i % 5 == 0 && t.end() == 0 && t.has_ended() {
                break;
            }
        }
        closed
    }

    /// When the app closes.
    pub(crate) fn close_terms(&self) {
        let mut all: Vec<Term> = self.terms.0.lock().unwrap().drain().map(|(_, t)| t).collect();
        if all.is_empty() {
            return;
        }
        all.iter_mut().for_each(Term::hang_up);
        std::thread::sleep(Duration::from_millis(200));
        for t in &all {
            t.end();
        }
    }
}

impl Term {
    fn has_ended(&self) -> bool {
        self.out.0.lock().unwrap().ended
    }

    /// As closing the window of a terminal does.
    fn hang_up(&mut self) {
        if !self.has_ended() {
            let _ = self.killer.kill();
        }
    }

    /// Stops what did not listen to that, such as what was started with `nohup`. How many there were.
    fn end(&self) -> usize {
        let ended = self.has_ended();
        let last = self.shells.len().saturating_sub(1);
        self.shells.iter().enumerate().map(|(i, shell)| end_session(*shell, ended || i < last)).sum()
    }

    fn resize(&self, cols: u16, rows: u16) {
        if let Some(m) = self.master.lock().unwrap().as_ref() {
            let _ = m.resize(size(cols, rows));
        }
    }
}

/// What runs in the session of a shell. Every shell has its own, and what it starts stays in it, also in the background.
#[cfg(unix)]
fn left_of(shell: u32, ended: bool) -> Vec<i32> {
    let shell = shell as i32;
    let session = |pid: i32| unsafe { libc::getsid(pid) };
    // The number of a shell that has ended is only given to another program once nothing is left of its session.
    if shell <= 1 || (ended && session(shell) == shell) {
        return vec![];
    }
    let Ok(all) = std::process::Command::new("ps").args(["-axo", "pid="]).output() else { return vec![] };
    let all = String::from_utf8_lossy(&all.stdout).into_owned();
    all.split_whitespace().filter_map(|p| p.parse().ok()).filter(|p| session(*p) == shell).collect()
}

#[cfg(unix)]
fn end_session(shell: u32, ended: bool) -> usize {
    let left = left_of(shell, ended);
    for p in &left {
        unsafe { libc::kill(*p, libc::SIGKILL) };
    }
    left.len()
}

/// Windows ends them with the terminal.
#[cfg(not(unix))]
fn left_of(_: u32, _: bool) -> Vec<i32> {
    vec![]
}

#[cfg(not(unix))]
fn end_session(_: u32, _: bool) -> usize {
    0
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
    use proptest::prelude::*;

    #[test]
    fn a_task_stays_closed_until_the_last_one_lets_go() {
        let home = std::env::temp_dir().join(format!("tota-closed-{}", std::process::id()));
        let e = Engine::new(home.clone(), Arc::new(|_, _| {}));
        let shut = |id: &str| e.terms.2.lock().unwrap().contains_key(id);
        let (one, two) = (Closed::new(&e, "a"), e.term_bar("a"));
        assert!(two.is_some() && shut("a") && !shut("b"));
        drop(two);
        assert!(shut("a"));
        drop(one);
        assert!(!shut("a"));
        _ = std::fs::remove_dir_all(home);
    }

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
    fn the_first_question_is_taken_out() {
        let mut text = "\x1b[?9001h\x1b[6nPS> \x1b[6n".to_string();
        assert!(take_question(&mut text));
        assert_eq!(text, "\x1b[?9001hPS> \x1b[6n", "programs that ask later get their answer from the window");
        assert!(!take_question(&mut "PS> ".to_string()));
    }

    #[test]
    fn only_the_newest_lines_are_kept() {
        let mut kept = "héllo wörld\n".repeat(KEPT / 8);
        trim(&mut kept);
        assert!(kept.len() < KEPT && kept.starts_with("héllo") && kept.ends_with("wörld\n"));
        // One line that is too long loses its start, not everything before the next line.
        for end in ["", "\n"] {
            let mut kept = format!("old\n{}€end{end}", "€".repeat(KEPT / 3));
            trim(&mut kept);
            assert!(kept.len() < KEPT && kept.len() > KEPT / 2 && kept.starts_with('€') && kept.ends_with(&format!("end{end}")));
        }
        let mut short = "one\n".to_string();
        trim(&mut short);
        assert_eq!(short, "one\n");
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..Default::default() })]

        /// However it is cut in pieces, the text stays the same.
        #[test]
        fn letters_stay_whole(text in "([a-z]|\\PC){0,60}", cuts in proptest::collection::vec(1usize..9, 1..40)) {
            let (bytes, mut fresh, mut out, mut at) = (text.as_bytes(), vec![], String::new(), 0);
            for n in cuts {
                let to = (at + n).min(bytes.len());
                fresh.extend_from_slice(&bytes[at..to]);
                at = to;
                out += &text_of(&mut fresh, false);
            }
            fresh.extend_from_slice(&bytes[at..]);
            while !fresh.is_empty() {
                out += &text_of(&mut fresh, true);
            }
            prop_assert_eq!(out, text);
        }
    }
}
