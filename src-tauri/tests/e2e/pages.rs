//! Pages the agent makes to explain something.

use super::proposals::tools;
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_kept_with_its_task() {
    let Some(t) = setup("pages") else { return };
    let page = "<p class=\"lead\">How it works</p><pre class=\"mermaid\">flowchart LR\n A --> B</pre>";
    let steps = tools(&[("show_page", json!({ "title": "How\nit works", "html": page })), ("show_page", json!({ "title": " ", "html": page })), ("show_page", json!({ "title": "Long", "html": "x".repeat(300_001) }))]);
    // Reading is enough to explain.
    let id = t.start(&steps, "ask").await;
    let r = t.done(&id).await;
    let made = tool(&r, "show_page");
    assert_eq!(made.iter().map(|m| (m.ok, m.text.as_str())).collect::<Vec<_>>(), [(Some(true), "How it works"), (Some(false), ""), (Some(false), "Long")], "{r:#?}");
    assert_eq!(t.engine.page(&id, &made[0].id).unwrap(), page);
    // Only a page is given out as one, and only from its own task.
    assert!(t.engine.page(&id, &made[1].id).is_err() && t.engine.shot(&id, &made[0].id).is_err());
    let other = t.start("hi", "ask").await;
    t.done(&other).await;
    assert!(t.engine.page(&other, &made[0].id).is_err());
    // It goes when the task does.
    let kept = made[0].id.clone();
    t.engine.delete(&id).await.unwrap();
    assert!(t.engine.page(&id, &kept).is_err() && !t.engine.paths.shots(&id).exists());
}
