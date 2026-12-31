//! The queue: one task after the other in each project.

use super::*;
use tota_lib::line;

impl T {
    async fn queue(&self, prompt: &str) -> String {
        self.start_with(prompt, "ask", |r| r.queue = true).await
    }
    async fn running(&self, id: &str) {
        self.until(id, "start", |r| r.status == Status::Running).await;
    }
    fn is(&self, id: &str) -> (Status, bool) {
        let r = self.engine.get_run(id).unwrap();
        (r.status, r.lined())
    }
    async fn why(&self, id: &str, has: &str) {
        for _ in 0..100 {
            if self.engine.get_run(id).unwrap().line_why.contains(has) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{:?}", self.engine.get_run(id).unwrap().line_why);
    }
}

const WAITS: (Status, bool) = (Status::Queued, true);

#[tokio::test(flavor = "multi_thread")]
async fn queued_tasks_run_one_after_the_other() {
    let Some(t) = setup("line") else { return };
    let e = &t.engine;
    let first = t.start("SLEEP 15", "code").await;
    t.running(&first).await;
    let (a, b, c) = (t.queue("ECHO a").await, t.queue("ECHO b").await, t.queue("ECHO c").await);
    t.why(&a, "Starts after").await;
    assert!([&a, &b, &c].iter().all(|id| t.is(id) == WAITS) && e.get_run(&b).unwrap().line_why.is_empty());

    // Another order, a word added to one, and one taken out.
    line::order(e, &[c.clone(), a.clone()]).unwrap();
    e.send(&c, "and this").unwrap();
    line::remove(e, &a).await.unwrap();
    assert!(e.get_run(&a).is_err() && t.is(&c) == WAITS);
    assert!(line::remove(e, &first).await.is_err() && line::start_now(e, &first).is_err());

    // Pausing stops what runs. The queue is still there afterwards, and goes on.
    e.set_paused(true);
    t.done(&first).await;
    t.why(&c, "paused").await;
    assert!(t.is(&c) == WAITS && t.is(&b) == WAITS);
    let d = t.queue("ECHO d").await;
    e.set_paused(false);
    let mut at = vec![];
    for id in [&c, &b, &d] {
        let r = t.done(id).await;
        assert_eq!((r.status, r.line), (Status::Done, None), "{r:#?}");
        at.push((r.line_at.unwrap(), r.updated_at));
    }
    assert!(at.windows(2).all(|w| w[0].0 <= w[1].0), "in order: {at:?}");
    assert!(e.get_run(&c).unwrap().messages.iter().any(|m| m.text == "and this"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_queue_outlives_a_restart_and_a_task_that_waits() {
    let Some(t) = setup("line-restart") else { return };
    let e = &t.engine;
    let first = t.start("SLEEP 15", "code").await;
    t.running(&first).await;
    let (a, b) = (t.queue("ECHO a").await, t.queue("ECHO b").await);
    t.why(&a, "Starts after").await;
    // Not in the queue anymore, so it runs next to the other one.
    line::start_now(e, &b).unwrap();
    t.done(&b).await;
    assert_eq!(t.is(&a), WAITS);

    // Every slot is taken in other places.
    let mut cfg = e.config();
    cfg.max_concurrent = 1;
    e.save_config(cfg).unwrap();
    let away = e.paths.home.join("elsewhere");
    std::fs::create_dir_all(&away).unwrap();
    let c = t.start_with("ECHO c", "ask", |r| (r.queue, r.workspace) = (true, away.display().to_string())).await;
    t.why(&c, "in another project").await;

    let again = Engine::new(e.paths.home.clone(), Arc::new(|_, _| {}));
    assert_eq!(again.get_run(&first).unwrap().status, Status::Stopped);
    assert!(again.get_run(&a).unwrap().lined());
    line::resume(&again);
    line::resume(&again);
    for _ in 0..1200 {
        if !again.get_run(&a).unwrap().active() && !again.held(&a) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(again.get_run(&a).unwrap().status, Status::Done);
    e.stop(&a);
    e.stop(&first);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_failures_in_a_row_hold_the_queue_until_they_are_seen() {
    let Some(t) = setup("line-fails") else { return };
    let e = &t.engine;
    let ids = [t.queue("FAIL").await, t.queue("FAIL").await, t.queue("ECHO after").await];
    for id in &ids[..2] {
        assert_eq!(t.done(id).await.status, Status::Error);
    }
    t.why(&ids[2], "last two failed").await;
    e.mark_seen(&ids[..2]);
    assert_eq!(t.done(&ids[2]).await.status, Status::Done);
}
