//! The user's terminal in a task's folder.

use super::*;
use std::sync::Mutex;

/// What all terminals said, to see why one did not say what was expected.
static SAID: Mutex<String> = Mutex::new(String::new());

type Heard = Arc<Mutex<Vec<Value>>>;

fn open(name: &str) -> Option<(T, Heard)> {
    let t = setup(name)?;
    let heard: Heard = Default::default();
    let to = heard.clone();
    let engine = Engine::new(t.engine.paths.home.clone(), Arc::new(move |name, v| if name == "tota:term" {
        SAID.lock().unwrap().push_str(v["text"].as_str().unwrap());
        to.lock().unwrap().push(v)
    }));
    Some((T { engine, repo: t.repo }, heard))
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    // A busy machine can take long to say much. That is fine as long as more comes.
    let (start, mut last, mut heard) = (std::time::Instant::now(), std::time::Instant::now(), 0);
    while last.elapsed() < Duration::from_secs(30) && start.elapsed() < Duration::from_secs(180) {
        if f() {
            return;
        }
        let now = SAID.lock().unwrap().len();
        if now != heard {
            (last, heard) = (std::time::Instant::now(), now);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let said = SAID.lock().unwrap().clone();
    let end = said.char_indices().rev().nth(1500).map_or(0, |(i, _)| i);
    panic!("timed out waiting for {what}. Last heard: {:?}", &said[end..]);
}

/// PowerShell can take long to start on a busy machine, and what is typed before that can get lost.
/// A prompt of the user's own can look like anything, so it does not wait forever.
async fn ready(shown: impl Fn() -> String) {
    for _ in 0..if cfg!(windows) { 200 } else { 0 } {
        if shown().contains("PS ") {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A word the shell has to work out, so that seeing it typed is not enough.
fn sum(word: &str) -> String {
    if cfg!(windows) { format!("echo {word}$(40+2)\r") } else { format!("echo {word}$((40+2))\r") }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_has_a_terminal_in_the_tasks_copy() {
    if inside_a_task() {
        return;
    }
    let Some((t, heard)) = open("term") else { return };
    let id = t.start("BUILD it", "code").await;
    let r = t.done(&id).await;
    let e = &t.engine;
    let shown = || e.term_open(&id, 100, 30, false).unwrap();
    let a = shown();
    assert!(a.copy && !a.ended && a.key > 0);
    ready(|| shown().text).await;
    e.term_write(&id, a.key, &sum("first")).unwrap();
    until("the answer", || shown().text.contains("first42")).await;

    // It is in the copy, where the agent's work is and the project's is not.
    let look = if cfg!(windows) { "Get-ChildItem -Name\r" } else { "ls\r" };
    e.term_write(&id, a.key, look).unwrap();
    until("the files", || shown().text.contains("hello.txt")).await;
    assert!(!t.repo.join("hello.txt").exists());

    // Coming back shows the same one, and what was sent on the way adds up to what is kept.
    let b = shown();
    assert_eq!(b.key, a.key);
    until("the last piece", || heard.lock().unwrap().iter().filter(|v| v["key"] == a.key).count() as u64 >= b.n).await;
    let all: Vec<Value> = heard.lock().unwrap().iter().filter(|v| v["key"] == a.key && v["n"].as_u64().unwrap() <= b.n).cloned().collect();
    assert!(all.iter().enumerate().all(|(i, v)| v["n"] == i as u64 + 1 && v["id"] == id), "{all:#?}");
    assert_eq!(all.iter().map(|v| v["text"].as_str().unwrap()).collect::<String>(), b.text);
    // The conversation knows nothing of it.
    assert!(!serde_json::to_string(&e.get_run(&id).unwrap()).unwrap().contains("first42"));

    // The shell ends, stays ended until the user wants a new one, and what was typed for the old one is lost.
    e.term_write(&id, a.key, "exit\r").unwrap();
    until("the end", || shown().ended).await;
    until("the news of it", || heard.lock().unwrap().iter().any(|v| v["key"] == a.key && v["ended"] == true)).await;
    let c = e.term_open(&id, 100, 30, true).unwrap();
    assert!(c.key != a.key && !c.ended && c.text.is_empty());
    e.term_write(&id, a.key, &sum("late")).unwrap();
    ready(|| shown().text).await;
    e.term_write(&id, c.key, &sum("next")).unwrap();
    until("the new one", || shown().text.contains("next42")).await;
    assert!(!shown().text.contains("late42"));

    // With the task goes its terminal, and what still runs in it.
    let wt = PathBuf::from(r.worktree.unwrap());
    if !cfg!(windows) {
        e.term_write(&id, c.key, "nohup sleep 4242 >/dev/null 2>&1 & echo pid=$!=\r").unwrap();
        let pid = || shown().text.split("pid=").filter_map(|s| s.split('=').next()?.parse::<i32>().ok()).next();
        until("the program", || pid().is_some()).await;
        let pid = pid().unwrap();
        let runs = || Command::new("ps").args(["-p", &pid.to_string()]).output().unwrap().status.success();
        assert!(runs());
        // Also when the shell it came from is not the last one.
        // Asked to `exit`, some shells first warn about what still runs.
        e.term_write(&id, c.key, "exec true\r").unwrap();
        until("the end", || shown().ended).await;
        assert!(runs());
        let d = e.term_open(&id, 100, 30, true).unwrap();
        // Nobody can open another one while the task goes.
        let (gone, opened) = tokio::join!(e.delete(&id), async {
            let mut opened = 0;
            for _ in 0..200 {
                opened += usize::from(e.term_open(&id, 80, 24, false).is_ok_and(|s| s.key != d.key));
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            opened
        });
        gone.unwrap();
        assert_eq!(opened, 0);
        until("it to stop", || !runs()).await;
    } else {
        e.delete(&id).await.unwrap();
    }
    assert!(!wt.exists() && e.term_open(&id, 80, 24, false).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_loud_terminal_waits_and_a_read_only_task_is_in_the_project() {
    let Some((t, heard)) = open("term-loud") else { return };
    let id = t.start("Hello", "ask").await;
    t.done(&id).await;
    let e = &t.engine;
    let a = e.term_open(&id, 80, 24, false).unwrap();
    assert!(!a.copy, "there is no copy to be in");
    // PowerShell is slow at this, so there it says less, in longer lines.
    let loud = if cfg!(windows) { "$long = 'x' * 50; 1..12000 | % { \"line $_ of many $long\" }; echo over$(40+2)\r" } else { "i=0; while [ $i -lt 60000 ]; do echo \"line $i of many\"; i=$((i+1)); done; echo over$((40+2))\r" };
    ready(|| e.term_open(&id, 80, 24, false).unwrap().text).await;
    e.term_write(&id, a.key, loud).unwrap();
    until("all of it", || e.term_open(&id, 80, 24, false).unwrap().text.contains("over42")).await;
    let kept = e.term_open(&id, 80, 24, false).unwrap();
    assert!(kept.text.len() < 500_000 && !kept.text.contains("line 17 of"), "only the end is kept");
    assert!(heard.lock().unwrap().iter().all(|v| v["text"].as_str().unwrap().len() <= 3 * 64 * 1024));

    // A letter whose second half is late does not make it send nothing, over and over.
    if !cfg!(windows) {
        e.term_write(&id, a.key, "printf '\\342'; sleep 1; printf '\\202\\254=late'; echo $((40+2))\r").unwrap();
        until("the whole letter", || e.term_open(&id, 80, 24, false).unwrap().text.contains("€=late42")).await;
        assert!(heard.lock().unwrap().iter().all(|v| v["ended"] == true || v["text"] != ""));
    }

    // After its changes were thrown away there is no place for one.
    let id = t.start("BUILD it", "code").await;
    t.done(&id).await;
    e.term_open(&id, 80, 24, false).unwrap();
    e.discard(&id).await.unwrap();
    assert!(e.term_open(&id, 80, 24, false).unwrap_err().contains("discarded"));
}
