//! Direct messages and threads, next to mentions.

use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use tota_lib::integrations::{SlackMessage, inbox, slack_post};
use tota_lib::slack::FRESH_MS;

/// What each conversation holds, oldest first: `D…` and `G…` are direct messages, `C1/ts` is a thread.
static TALK: Mutex<BTreeMap<String, Vec<Value>>> = Mutex::new(BTreeMap::new());
static SCOPES: AtomicBool = AtomicBool::new(true);
static FAILS: AtomicBool = AtomicBool::new(false);
/// They share the conversations above.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// The threads that were read. Other tests read some of them meanwhile.
static ASKED: Mutex<Vec<String>> = Mutex::new(vec![]);

/// What Slack adds to the message a thread is under. It names the first few people only.
fn as_root(root: &mut Value, t: &[Value]) {
    let mut who: Vec<&Value> = t[1..].iter().map(|m| &m["user"]).collect();
    who.dedup();
    let n = who.len();
    who.truncate(5);
    (root["reply_count"], root["reply_users"], root["reply_users_count"], root["latest_reply"]) = (json!(t.len() - 1), json!(who), json!(n), t[t.len() - 1]["ts"].clone());
}

pub fn service(path: &str) -> Option<Value> {
    let arg = |k: &str| path.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{k}="))).unwrap_or("").to_string();
    let (channel, talk) = (arg("channel"), TALK.lock().unwrap());
    if path.contains("conversations.list") && path.contains("im") && arg("types").contains("mpim") {
        if !SCOPES.load(Ordering::SeqCst) {
            return Some(json!({ "ok": false, "error": "missing_scope", "needed": "im:read" }));
        }
        let mut all: Vec<Value> = talk.keys().filter(|k| !k.contains('/') && k.starts_with('D')).map(|k| json!({ "id": k, "is_im": true, "user": "U9" })).collect();
        all.extend(talk.keys().filter(|k| !k.contains('/') && k.starts_with('G')).map(|k| json!({ "id": k, "is_mpim": true })));
        all.push(json!({ "id": "DBOT", "is_im": true, "user": "USLACKBOT" }));
        return Some(json!({ "ok": true, "channels": all }));
    }
    if path.contains("users.info") && arg("user") == "U404" {
        return Some(json!({ "ok": false, "error": "user_not_found" }));
    }
    if path.contains("users.info") && arg("user") == "U8" {
        return Some(json!({ "ok": true, "user": { "id": "U8", "name": "sam", "real_name": "Sam" } }));
    }
    if path.contains("conversations.replies") && FAILS.load(Ordering::SeqCst) {
        return Some(json!({ "ok": false, "error": "internal_error" }));
    }
    if path.contains("conversations.replies") {
        ASKED.lock().unwrap().push(arg("ts"));
        // In parts, each with the first message on top.
        let after: f64 = arg("oldest").parse().unwrap_or(0.0);
        let mut all = talk.get(&format!("{channel}/{}", arg("ts"))).cloned().unwrap_or_default();
        all.retain(|m| m["ts"] == arg("ts").as_str() || m["ts"].as_str().unwrap().parse::<f64>().unwrap() > after);
        let from = arg("cursor").parse().unwrap_or(1);
        let part: Vec<&Value> = all.iter().take(1).chain(all.iter().skip(from).take(20)).collect();
        let next = if from + 20 < all.len() { (from + 20).to_string() } else { String::new() };
        return Some(json!({ "ok": true, "messages": part, "response_metadata": { "next_cursor": next } }));
    }
    if path.contains("conversations.history") && !channel.starts_with('C') {
        assert_ne!(channel, "DBOT");
        if channel == "DGONE" {
            return Some(json!({ "ok": false, "error": "channel_not_found" }));
        }
        let mut all = talk[&channel].clone();
        all.iter_mut().for_each(|m| {
            if let Some(t) = talk.get(&format!("{channel}/{}", m["ts"].as_str().unwrap())) {
                as_root(m, t);
            }
        });
        all.reverse();
        return Some(json!({ "ok": true, "messages": all }));
    }
    if path.contains("conversations.history") && channel == "C2" {
        return Some(json!({ "ok": true, "messages": [] }));
    }
    // The first messages of threads stand in the channel, with who answered.
    if path.contains("conversations.history") {
        let mut all: Vec<Value> = SLACK.lock().unwrap().iter().map(|(ts, t)| json!({ "ts": ts, "text": t, "user": "U1" })).collect();
        for (k, t) in talk.iter().filter(|(k, t)| k.starts_with("C1/") && t[0]["old"].is_null()) {
            let mut root = t[0].clone();
            as_root(&mut root, t);
            assert!(k.ends_with(root["ts"].as_str().unwrap()));
            all.push(root);
        }
        // Replies that were sent to the channel too.
        all.extend(talk.get("C1+").into_iter().flatten().cloned());
        all.reverse();
        return Some(json!({ "ok": true, "messages": all }));
    }
    None
}

#[tokio::test(flavor = "multi_thread")]
async fn direct_messages_and_threads_wait_until_they_are_answered() {
    let _one = ONE.lock().await;
    TALK.lock().unwrap().clear();
    let Some(t) = setup("slack-direct") else { return };
    FRESH_MS.store(0, Ordering::SeqCst);
    let now = tota_lib::util::now_ms() / 1000;
    let at = |ago: u64| format!("{}.000100", now - ago);
    let m = |who: &str, ago: u64, text: &str| json!({ "user": who, "ts": at(ago), "text": text });
    let put = |k: &str, all: Vec<Value>| drop(TALK.lock().unwrap().insert(k.into(), all));
    let read = || async {
        let feed = inbox(&t.engine, &t.repo.display().to_string()).await.slack;
        assert!(feed.error.is_none(), "{feed:?}");
        let ours = feed.items.into_iter().filter(|m| m.why != "mention" || m.text.contains("UME")).map(|m| (m.why.clone(), m.channel_id.clone(), m.text.clone(), m)).collect::<Vec<_>>();
        (ours, feed.note)
    };
    let mut bot = m("UBOT", 5, "Build done");
    bot["bot_id"] = json!("B1");
    // Slack lists it, but won't show it. The others still get their turn.
    put("DGONE", vec![]);
    put("D1", vec![m("U9", 90, "old question"), m("UME", 80, "old answer"), m("U9", 70, "hey"), m("U9", 60, "can you look?"), bot]);
    put("D2", vec![m("U9", 50, "done?"), m("UME", 40, "yes")]);
    put("D3", vec![m("U9", 20 * 86_400, "from long ago")]);
    put("G1", vec![m("U9", 30, "lunch?")]);
    // One the user started, one they wrote in, one of others, and one with more people than Slack names.
    let (a, b, c, d) = (at(1000), at(1001), at(1002), at(1003));
    put(&format!("C1/{a}"), vec![m("UME", 1000, "mine"), m("U9", 20, "nice one")]);
    put(&format!("C1/{b}"), vec![m("U9", 1001, "theirs"), m("UME", 900, "hm"), m("U9", 25, "still broken")]);
    put(&format!("C1/{c}"), vec![m("U9", 1002, "others"), m("U8", 10, "not for you")]);
    let crowd = ["U2", "U3", "U4", "U5", "U6", "UME", "U7"].iter().enumerate().map(|(i, u)| m(u, 500 - i as u64, "more"));
    put(&format!("C1/{d}"), std::iter::once(m("U9", 1003, "crowd")).chain(crowd).collect());

    let mut cfg = t.engine.config();
    cfg.desk.slack_user = "UME".into();
    t.engine.save_config(cfg).unwrap();
    // A bot has no direct messages of the user's.
    assert!(read().await.0.iter().all(|(why, ..)| why == "thread"));
    t.engine.update_secrets(|s| s.slack_token = "xoxp-1".into()).unwrap();

    let (all, note) = read().await;
    let short: Vec<(&str, &str, &str)> = all.iter().map(|(w, c, t, _)| (w.as_str(), c.as_str(), t.as_str())).collect();
    assert_eq!(short, [("thread", "C1", "nice one"), ("thread", "C1", "still broken"), ("direct", "G1", "lunch?"), ("direct", "D1", "hey\ncan you look?"), ("thread", "C1", "more")], "{note}");
    assert!(note.is_empty());
    // An answer goes where the message is: under a direct one, and in the thread it belongs to.
    assert_eq!((all[3].3.thread.as_str(), &all[3].3.ts, &all[3].3.latest, &all[0].3.thread), ("", &at(70), &at(60), &a));

    // Threads are read again only when something was said.
    let mut still = false;
    for _ in 0..5 {
        ASKED.lock().unwrap().clear();
        read().await;
        still |= ASKED.lock().unwrap().is_empty();
    }
    assert!(still);

    // Answered, they go. Named in a thread is a mention.
    TALK.lock().unwrap().get_mut("D1").unwrap().push(m("UME", 4, "on it"));
    TALK.lock().unwrap().get_mut(&format!("C1/{a}")).unwrap().push(m("UME", 3, "thanks"));
    TALK.lock().unwrap().get_mut(&format!("C1/{b}")).unwrap().push(m("U9", 2, "<@UME> UME?"));
    let (all, _) = read().await;
    let short: Vec<(&str, &str)> = all.iter().map(|(w, c, ..)| (w.as_str(), c.as_str())).collect();
    assert_eq!(short, [("mention", "C1"), ("direct", "G1"), ("thread", "C1")]);

    // A reply sent from here counts at once, even when everything was just read.
    FRESH_MS.store(60_000, Ordering::SeqCst);
    read().await;
    TALK.lock().unwrap().get_mut("G1").unwrap().push(m("UME", 1, "sure"));
    assert!(read().await.0.iter().any(|x| x.1 == "G1"), "not read again so soon");
    slack_post(&t.engine, "G1", "", "sure").await.unwrap();
    assert!(!read().await.0.iter().any(|x| x.1 == "G1"));
    TALK.lock().unwrap().get_mut("G1").unwrap().push(m("U9", 0, "great"));
    FRESH_MS.store(0, Ordering::SeqCst);

    // A message that names the user, answered in its thread: what came after is one line, not two.
    let f = at(1004);
    put(&format!("C1/{f}"), vec![m("U9", 1004, "<@UME> UME, a look?"), m("U8", 11, "me too")]);
    let of = |all: &[(String, String, String, tota_lib::integrations::SlackMessage)]| all.iter().filter(|x| x.3.thread == f).map(|x| (x.0.clone(), x.2.contains("a look?"))).collect::<Vec<_>>();
    assert_eq!(of(&read().await.0), [("mention".to_string(), true)]);
    // Who follows it without a word sees the replies too, on the same line.
    TALK.lock().unwrap().get_mut(&format!("C1/{f}")).unwrap()[0]["subscribed"] = json!(true);
    TALK.lock().unwrap().get_mut(&format!("C1/{f}")).unwrap().push(m("U8", 9, "any news?"));
    let (all, _) = read().await;
    let line = all.iter().find(|x| x.3.thread == f).unwrap();
    // With who said what, because the question and the replies are from different people.
    let said: Vec<(&str, &str)> = line.2.lines().filter_map(|l| l.split_once(": ")).collect();
    assert!(said.len() == 3 && said[0].1.contains("a look?") && said[0].0 != said[1].0 && said[1].0 == said[2].0 && line.3.user == said[2].0, "{line:?}");
    assert!(of(&all).len() == 1 && line.0 == "mention" && line.3.latest == at(9), "{line:?}");
    TALK.lock().unwrap().get_mut(&format!("C1/{f}")).unwrap().push(m("UME", 8, "looking"));
    assert!(of(&read().await.0).is_empty());
    TALK.lock().unwrap().get_mut(&format!("C1/{f}")).unwrap().push(m("U9", 7, "thanks"));
    assert_eq!(of(&read().await.0), [("thread".to_string(), false)]);
    TALK.lock().unwrap().remove(&format!("C1/{f}"));

    // A long one is cut, but not what it began with, nor what names the user.
    let long = at(1005);
    let mut all: Vec<Value> = std::iter::once(m("U9", 1005, "<@UME> UME the question")).chain((0..30).map(|i| m("U8", 400 - i, &format!("reply {i}.")))).collect();
    all[0]["subscribed"] = json!(true);
    all[12]["text"] = json!("<@UME> UME in the middle");
    put(&format!("C1/{long}"), all);
    let (all, _) = read().await;
    let text = &all.iter().find(|x| x.3.thread == long).unwrap().2;
    assert!(["the question", "in the middle", "reply 29."].iter().all(|w| text.contains(w)) && !text.contains("reply 5.") && text.matches('…').count() == 2, "{text}");
    TALK.lock().unwrap().remove(&format!("C1/{long}"));

    // Slack can't give the thread for a moment. What was known of it stays, a mention sent to the channel too joins it,
    // and after that everything is read again.
    let g = at(1006);
    let say = |v: Value| TALK.lock().unwrap().get_mut(&format!("C1/{g}")).unwrap().push(v);
    let line = || async { read().await.0.into_iter().filter(|x| x.3.thread == at(1006)).map(|x| (x.0, x.2)).collect::<Vec<_>>() };
    put(&format!("C1/{g}"), vec![m("UME", 1006, "mine"), m("U9", 6, "first reply")]);
    assert_eq!(line().await, [("thread".to_string(), "first reply".to_string())]);
    FAILS.store(true, Ordering::SeqCst);
    let mut also = m("U9", 5, "<@UME> UME, second");
    also["thread_ts"] = json!(g);
    say(also.clone());
    assert_eq!(line().await, [("thread".to_string(), "first reply".to_string())]);
    TALK.lock().unwrap().insert("C1+".into(), vec![also]);
    let l = line().await;
    assert!(l.len() == 1 && l[0].0 == "mention" && l[0].1.contains("first reply") && l[0].1.contains("second"), "{l:?}");
    FAILS.store(false, Ordering::SeqCst);
    say(m("U9", 4, "third"));
    let l = line().await;
    assert!(l.len() == 1 && l[0].1.lines().count() == 3 && l[0].1.ends_with("third"), "{l:?}");
    TALK.lock().unwrap().retain(|k, _| k != "C1+" && *k != format!("C1/{g}"));

    // A direct message answered in a thread below it is answered, also when many wrote there. The next one is not.
    let h = at(300);
    put("D4", vec![m("U9", 300, "in a thread, please"), m("U9", 299, "and this?")]);
    let crowd = ["U2", "U3", "U4", "U5", "U6", "UME"].iter().enumerate().map(|(i, u)| m(u, 200 - i as u64, "ok"));
    put(&format!("D4/{h}"), std::iter::once(m("U9", 300, "in a thread, please")).chain(crowd).collect());
    let four = || async { read().await.0.into_iter().filter(|x| x.1 == "D4").map(|x| (x.0, x.2)).collect::<Vec<_>>() };
    assert_eq!(four().await, [("direct".to_string(), "and this?".to_string())]);
    // What others add there is a line of its own.
    TALK.lock().unwrap().get_mut(&format!("D4/{h}")).unwrap().push(m("U9", 100, "great"));
    assert_eq!(four().await, [("thread".to_string(), "great".to_string()), ("direct".to_string(), "and this?".to_string())]);
    // Someone goes on after the user answered, and Slack can't give it for a moment: better to list it than to lose it.
    put(&format!("D4/{h}"), vec![m("U9", 300, "in a thread, please"), m("UME", 200, "ok")]);
    t.engine.update_secrets(|s| s.slack_token = "xoxp-2".into()).unwrap();
    assert_eq!(four().await.len(), 1);
    TALK.lock().unwrap().get_mut(&format!("D4/{h}")).unwrap().push(m("U9", 90, "one more thing"));
    FAILS.store(true, Ordering::SeqCst);
    assert_eq!(four().await, [("direct".to_string(), "in a thread, please\nand this?".to_string())]);
    FAILS.store(false, Ordering::SeqCst);
    assert_eq!(four().await, [("thread".to_string(), "one more thing".to_string()), ("direct".to_string(), "and this?".to_string())]);
    TALK.lock().unwrap().retain(|k, _| !k.starts_with("D4"));

    // Someone Slack doesn't know keeps the name that is in the message, also the second time.
    put("D7", vec![m("U9", 60, "<@U404|sam> said so")]);
    for _ in 0..2 {
        assert!(read().await.0.iter().any(|x| x.2 == "@sam said so"));
    }
    TALK.lock().unwrap().remove("D7");

    // A very long thread is read in turns, and then only again for something new.
    let long = at(1007);
    put(&format!("C1/{long}"), std::iter::once(m("UME", 1007, "long")).chain((0..250).map(|i| m("U9", 900 - i, &format!("no {i}.")))).collect());
    for _ in 0..3 {
        read().await;
    }
    let ends = |all: Vec<(String, String, String, SlackMessage)>, with: &str| all.iter().any(|x| x.3.thread == long && x.2.ends_with(with));
    // Only this test's user is in these, so nobody else reads them.
    let count = |ts: &str| std::mem::take(&mut *ASKED.lock().unwrap()).iter().filter(|x| *x == ts).count();
    count(&long);
    assert!(ends(read().await.0, "no 249."));
    assert_eq!(count(&long), 0);
    TALK.lock().unwrap().get_mut(&format!("C1/{long}")).unwrap().push(m("U9", 3, "news"));
    assert!(ends(read().await.0, "news"));
    assert_eq!(count(&long), 1);
    TALK.lock().unwrap().remove(&format!("C1/{long}"));

    // Two in the same thousandth of a second are two. A deleted one goes, and is not asked for again.
    let i = at(1008);
    let exact = |micros: &str, text: &str| json!({ "user": "U9", "ts": format!("{}.{micros}", now - 50), "text": text });
    put(&format!("C1/{i}"), vec![m("UME", 1008, "mine"), exact("123456", "one")]);
    let line = || async { read().await.0.into_iter().find(|x| x.3.thread == at(1008)).map(|x| x.2).unwrap_or_default() };
    let edit = |f: &dyn Fn(&mut Vec<Value>)| f(TALK.lock().unwrap().get_mut(&format!("C1/{i}")).unwrap());
    assert_eq!(line().await, "one");
    edit(&|t| t.push(exact("123789", "two")));
    assert_eq!(line().await, "one\ntwo");
    edit(&|t| drop(t.pop()));
    assert_eq!(line().await, "one");
    count(&i);
    line().await;
    assert_eq!(count(&i), 0);
    TALK.lock().unwrap().remove(&format!("C1/{i}"));

    // Many the user is in go on at once, next to new ones in a busy channel. None of theirs has to wait.
    let ask = |n: u64| m("U9", 700 - n, &format!("ask {n}."));
    let below = |n: u64| if n < 14 { format!("D5/{}", at(700 - n)) } else { format!("C1/{}", at(1500 + n)) };
    let all_say = |v: Value| (0..28).for_each(|n| TALK.lock().unwrap().get_mut(&below(n)).unwrap().push(v.clone()));
    let lines = || async { read().await.0.into_iter().filter(|x| x.1 == "D5" || (at(1530)..at(1510)).contains(&x.3.thread)).map(|x| x.2).collect::<Vec<_>>() };
    put("D5", (0..14).map(ask).collect());
    (0..14).for_each(|n| put(&below(n), vec![ask(n), m("UME", 650, "done")]));
    (14..28).for_each(|n| put(&below(n), vec![m("U9", 1500 + n, "<@UME> UME, a question"), m("UME", 650, "answer")]));
    for _ in 0..4 {
        lines().await;
    }
    assert_eq!(lines().await, Vec::<String>::new());
    (0..15).for_each(|n| put(&format!("C1/{}", at(1400 + n)), vec![m("U7", 1400 + n, "busy"), m("UME", 1300, "yes"), m("U7", 70, "busy too")]));
    all_say(m("U9", 80, "more"));
    let all = lines().await;
    assert!(all.len() == 28 && all.iter().all(|l| l == "more"), "{all:?}");
    // What the user adds is no news to them.
    all_say(m("UME", 65, "thanks"));
    assert_eq!(lines().await, Vec::<String>::new());
    TALK.lock().unwrap().retain(|k, t| !k.starts_with("D5") && t.first().is_none_or(|m| m["text"] != "busy" && !m["text"].as_str().unwrap().ends_with("a question")));

    // The first answer to something the user wrote to someone comes before new threads in a channel, newer or not.
    let mine = at(690);
    put("D5", vec![m("UME", 690, "can you?")]);
    read().await;
    put(&format!("D5/{mine}"), vec![m("UME", 690, "can you?"), m("U9", 60, "sure")]);
    (0..15).for_each(|n| put(&format!("C1/{}", at(1400 + n)), vec![m("U7", 1400 + n, "busy"), m("UME", 1300, "yes"), m("U7", 50, "busy too")]));
    assert_eq!(lines().await, ["sure"]);
    TALK.lock().unwrap().retain(|k, t| !k.starts_with("D5") && t.first().is_none_or(|m| m["text"] != "busy"));

    // The ones that left the channel's newest messages take turns.
    let old = |n: u64| format!("C1/{}", at(1600 + n));
    (0..15).for_each(|n| put(&old(n), vec![m("UME", 1600 + n, "older"), m("U9", 1550, "yes")]));
    read().await;
    read().await;
    (0..15).for_each(|n| {
        let mut talk = TALK.lock().unwrap();
        let t = talk.get_mut(&old(n)).unwrap();
        t[0]["old"] = json!(true);
        t.push(m("U9", 60, "one more"));
    });
    // The threads from before this are old ones by now too.
    for _ in 0..7 {
        read().await;
    }
    assert_eq!(read().await.0.iter().filter(|x| x.2.ends_with("one more")).count(), 15);
    (0..15).for_each(|n| drop(TALK.lock().unwrap().remove(&old(n))));

    // At a start with more threads than one look can read, what the user answered stays away.
    for n in 0..30 {
        put(&format!("C1/{}", at(2000 + n)), vec![m("U9", 2000 + n, "<@UME> UME, old question"), m("UME", 1900, "answer")]);
    }
    t.engine.update_secrets(|s| s.slack_token = "xoxp-3".into()).unwrap();
    assert!(read().await.0.iter().all(|x| !x.2.contains("old question")));
    TALK.lock().unwrap().retain(|_, t| !t.iter().any(|m| m["text"].as_str().unwrap().contains("old question")));

    // Nothing from a channel that was taken off the list, also when its threads are known.
    let only = |list: &str| {
        let mut cfg = t.engine.config();
        cfg.slack_channels = list.into();
        t.engine.save_config(cfg).unwrap();
    };
    only("#quiet");
    let (all, _) = read().await;
    assert!(all.iter().any(|x| x.1 == "G1") && all.iter().all(|x| x.1 != "C1"), "{all:?}");
    only("");
    assert!(read().await.0.iter().any(|x| x.1 == "C1"));

    // On Today they are listed, and nothing starts by itself, however far Tota may go with mentions.
    let mut cfg = t.engine.config();
    (cfg.desk.on, cfg.desk.mentions) = (true, tota_lib::store::Level::Do);
    cfg.desk.projects.insert("slack".into(), t.repo.display().to_string());
    t.engine.save_config(cfg).unwrap();
    TALK.lock().unwrap().remove(&format!("C1/{b}"));
    tota_lib::desk::refresh(&t.engine).await;
    let desk = tota_lib::desk::current(&t.engine);
    let g = desk.items.iter().find(|i| i.source.channel == "G1").unwrap();
    assert_eq!((g.kind.as_str(), g.source.label.as_str(), g.held.is_none()), ("message", "Group message", true));
    assert!(t.engine.list_runs().iter().all(|r| r.source.as_ref().is_none_or(|s| s.channel != "G1")));
    // Started by the user, the reply it writes waits for them.
    let r = tota_lib::desk::start(&t.engine, &g.key).await.unwrap();
    let r = t.done(&r.id).await;
    assert!(!r.auto_send && r.untrusted && r.messages[0].text.contains("wrote to the user"), "{r:#?}");

    // Without the permission the rest still works, and it says what is missing. Switched off, nobody asks.
    SCOPES.store(false, Ordering::SeqCst);
    let (all, note) = read().await;
    assert!(note.contains("im:read") && all.iter().any(|x| x.0 == "thread"), "{note}");
    let mut cfg = t.engine.config();
    (cfg.desk.slack_direct, cfg.desk.slack_threads) = (false, false);
    t.engine.save_config(cfg).unwrap();
    let (all, note) = read().await;
    assert!(note.is_empty() && all.is_empty(), "{all:?}");
}

/// A routine that starts from Slack messages of one kind, after its first look.
async fn watching(t: &T, id: &str, trigger: Value) {
    let mut trigger = trigger;
    trigger["kind"] = json!("slack");
    let r: Routine = serde_json::from_value(json!({ "id": id, "title": id, "enabled": true, "workspace": t.repo.display().to_string(), "mode": "ask", "instruction": "ECHO look", "trigger": trigger })).unwrap();
    routines::validate(&r).unwrap();
    t.engine.update_routines(|all| *all = vec![r]).unwrap();
    routines::tick(&t.engine).await;
    assert_eq!(t.engine.routines()[0].last_error, None);
    assert!(t.started(id).is_empty(), "what is there already starts nothing");
}

impl T {
    fn started(&self, routine: &str) -> Vec<(String, tota_lib::store::Source)> {
        self.engine.list_runs().into_iter().filter(|r| r.routine_id.as_deref() == Some(routine)).map(|r| (self.engine.get_run(&r.id).unwrap().messages[0].text.clone(), r.source)).filter_map(|(text, s)| Some((text, s?))).collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn routines_start_from_every_kind_of_slack_message() {
    let _one = ONE.lock().await;
    TALK.lock().unwrap().clear();
    let Some(t) = setup("slack-routines") else { return };
    SCOPES.store(true, Ordering::SeqCst);
    FAILS.store(false, Ordering::SeqCst);
    FRESH_MS.store(0, Ordering::SeqCst);
    let now = tota_lib::util::now_ms() / 1000;
    let at = |ago: u64| format!("{}.000100", now - ago);
    let m = |who: &str, ago: u64, text: &str| json!({ "user": who, "ts": at(ago), "text": text });
    let say = |k: &str, v: Value| TALK.lock().unwrap().entry(k.into()).or_default().push(v);
    let trouble = |t: &T| t.engine.routines()[0].last_error.clone().unwrap_or_default();
    let (a, b) = (at(1000), at(1001));
    say(&format!("C1/{a}"), m("U9", 1000, "deploy is slow"));
    say(&format!("C1/{a}"), m("U8", 900, "routinely"));
    say(&format!("C1/{b}"), m("U9", 1001, "<@UME> an old mention"));
    say(&format!("C1/{b}"), m("U8", 901, "same here"));
    say("D7", m("U9", 800, "an old question"));

    // Nobody told Tota who the user is, so it says that instead of never starting.
    let r: Routine = serde_json::from_value(json!({ "id": "m", "title": "m", "enabled": true, "workspace": t.repo.display().to_string(), "mode": "ask", "instruction": "ECHO", "trigger": { "kind": "slack", "messages": "mentions" } })).unwrap();
    t.engine.update_routines(|all| *all = vec![r]).unwrap();
    routines::tick(&t.engine).await;
    assert!(trouble(&t).contains("which person in Slack"));
    let mut cfg = t.engine.config();
    // Off in the lists, but the routine asks for them.
    (cfg.desk.slack_user, cfg.desk.slack_direct, cfg.desk.slack_threads, cfg.max_routine_runs_per_day) = ("UME".into(), false, false, 100);
    t.engine.save_config(cfg).unwrap();

    // Mentions, in a channel and in a thread. What others add below one is not another.
    watching(&t, "mentions", json!({ "messages": "mentions" })).await;
    say(&format!("C1/{a}"), m("U9", 100, "<@UME> can you look?"));
    routines::tick(&t.engine).await;
    say(&format!("C1/{a}"), m("U8", 90, "yes please"));
    routines::tick(&t.engine).await;
    let got = t.started("mentions");
    assert!(got.len() == 1 && got[0].0.contains("can you look?") && got[0].1.ts == a && got[0].1.channel == "C1", "{got:?}");
    say(&format!("C1/{a}"), m("U9", 80, "<@UME> ping"));
    routines::tick(&t.engine).await;
    assert_eq!(t.started("mentions").len(), 2);

    // "Run now" takes the last one, also once it is answered.
    say(&format!("C1/{a}"), m("UME", 75, "done"));
    say(&format!("C1/{b}"), m("UME", 74, "done"));
    let now_on = |word: &'static str| {
        t.engine.update_routines(|all| all[0].trigger.keyword = word.into()).unwrap();
        async { t.engine.get_run(&routines::run_now(&t.engine, "mentions").await.unwrap().id).unwrap() }
    };
    let r = now_on("").await;
    assert!(r.messages[0].text.contains("ping") && r.source.unwrap().ts == a, "in a thread");
    let r = now_on("old").await;
    assert!(r.messages[0].text.contains("an old mention") && r.source.unwrap().ts == b, "further back, when that has the word");
    // What was chosen for Slack once says nothing about another trigger.
    t.engine.update_routines(|all| all[0].trigger.kind = "linear".into()).unwrap();
    assert!(!routines::run_now(&t.engine, "mentions").await.is_ok_and(|r| r.source.is_some_and(|s| s.kind == "slack")));

    // Direct messages: only with the user's own token, and only once the other is done typing.
    let r = Routine { trigger: tota_lib::store::Trigger { kind: "slack".into(), messages: "direct".into(), ..Default::default() }, ..t.engine.routines().remove(0) };
    t.engine.update_routines(|all| *all = vec![r]).unwrap();
    routines::tick(&t.engine).await;
    assert!(trouble(&t).contains("your own Slack token"), "{}", trouble(&t));
    t.engine.update_secrets(|s| s.slack_token = "xoxp-r".into()).unwrap();
    watching(&t, "direct", json!({ "messages": "direct" })).await;
    // Nothing to run on is no reason not to try it. That only reads, whatever the routine may do.
    t.engine.update_routines(|all| (all[0].mode, all[0].autopilot, all[0].trigger.keyword) = ("code".into(), true, "nobody says this".into())).unwrap();
    let run = routines::run_now(&t.engine, "direct").await.unwrap();
    assert!(!run.edits() && !run.autopilot && run.source.is_none() && run.title.starts_with("Try-out") && t.engine.routines()[0].history.last().unwrap().run_id == Some(run.id));
    let mut only = t.engine.routines().remove(0);
    (only.id, only.mode, only.autopilot, only.trigger.keyword) = ("direct".into(), "ask".into(), false, String::new());
    t.engine.update_routines(|all| *all = vec![only]).unwrap();
    say("D7", m("U9", 70, "is the api down?"));
    say("D8", m("U8", 0, "hey"));
    routines::tick(&t.engine).await;
    let got = t.started("direct");
    assert!(got.len() == 1 && got[0].0.contains("is the api down?") && got[0].1.ts.is_empty() && got[0].1.channel == "D7", "{got:?}");
    // They are still not on Today, where the user turned them off. Neither is a mention in a thread, while a routine reads those.
    let listed = || async { inbox(&t.engine, &t.repo.display().to_string()).await.slack.items };
    let mentions = Routine { trigger: tota_lib::store::Trigger { kind: "slack".into(), messages: "mentions".into(), ..Default::default() }, id: "more".into(), ..t.engine.routines().remove(0) };
    t.engine.update_routines(|all| all.push(mentions)).unwrap();
    assert!(listed().await.iter().all(|m| m.why == "mention" && !m.text.contains("ping")), "{:?}", listed().await);

    // What was said between saving a routine and its first look is new, however soon that was.
    let fresh: Routine = serde_json::from_value(json!({ "id": "soon", "title": "soon", "enabled": true, "workspace": t.repo.display().to_string(), "mode": "ask", "instruction": "ECHO", "createdAt": (now - 75) * 1000, "trigger": { "kind": "slack", "messages": "direct" } })).unwrap();
    t.engine.update_routines(|all| *all = vec![fresh]).unwrap();
    routines::tick(&t.engine).await;
    routines::tick(&t.engine).await;
    let got = t.started("soon");
    assert!(got.len() == 1 && got[0].0.contains("is the api down?"), "{got:?}");
    // One whose first look came much later, such as after Slack was connected, starts from now.
    let late: Routine = serde_json::from_value(json!({ "id": "late", "title": "late", "enabled": true, "workspace": t.repo.display().to_string(), "mode": "ask", "instruction": "ECHO", "createdAt": (now - 3600) * 1000, "trigger": { "kind": "slack", "messages": "direct" } })).unwrap();
    t.engine.update_routines(|all| *all = vec![late]).unwrap();
    routines::tick(&t.engine).await;
    routines::tick(&t.engine).await;
    assert!(t.started("late").is_empty());

    // A word in a channel, also in a thread, with what was said before it. Names count as they are shown.
    watching(&t, "word", json!({ "channel": "#eng", "keyword": "@sam" })).await;
    t.engine.update_routines(|all| all[0].created_at = (now - 500) * 1000).unwrap();
    say(&format!("C1/{a}"), m("U9", 60, "<@U8> over to you"));
    routines::tick(&t.engine).await;
    routines::tick(&t.engine).await;
    let got = t.started("word");
    assert!(got.len() == 1 && got[0].0.contains("@Sam over to you") && got[0].0.contains("deploy is slow") && got[0].1.ts == a, "{got:?}");

    // Alerts of apps, when wanted, and never what Tota itself wrote.
    let alert = |ts: u64, user: &str| json!({ "bot_id": "B1", "user": user, "username": "Pager", "ts": at(ts), "text": "", "attachments": [{ "title": "CPU high", "text": "on web-1" }] });
    for (id, apps, n) in [("quiet", false, 0), ("alerts", true, 1)] {
        watching(&t, id, json!({ "channel": "#eng", "bots": apps })).await;
        say("C1+", alert(50 - n as u64 * 2, "UPAGER"));
        say("C1+", alert(49 - n as u64 * 2, "U1"));
        routines::tick(&t.engine).await;
        let got: Vec<_> = t.started(id).into_iter().filter(|g| g.0.contains("Slack #eng") && g.0.contains("CPU")).collect();
        assert_eq!(got.len(), n, "{got:?}");
        assert!(got.iter().all(|g| g.0.contains("on web-1") && g.0.contains("Pager")));
    }
}

/// With the Slack that is connected in Tota, which it only reads. A stand-in does the tasks, so nothing is paid for.
/// It prints counts and errors, never what was written, and keeps nothing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "reads your Slack"]
async fn live_slack_starts_routines() {
    let t = setup("live-slack").unwrap();
    let e = &t.engine;
    let home = tota_lib::util::home_dir().join(".tota");
    let read = |f: &str| serde_json::from_str::<Value>(&std::fs::read_to_string(home.join(f)).unwrap_or_default()).unwrap_or(Value::Null);
    let token = read("secrets.json")["slackToken"].as_str().unwrap_or("").to_string();
    assert!(!token.is_empty(), "connect Slack in Tota first");
    // SAFETY: this test runs by itself.
    unsafe { std::env::remove_var("TOTA_EMULATOR") };
    e.update_secrets(|s| s.slack_token = token).unwrap();
    let user = read("state.json")["desk"]["slackUser"].as_str().unwrap_or("").to_string();
    e.update_config(|c| {
        c.desk.slack_user = user;
        (c.desk.slack_direct, c.desk.slack_threads, c.max_routine_runs_per_day) = (true, true, 20);
        Ok(())
    })
    .unwrap();
    let mut wrong = vec![];
    match tota_lib::slack::for_user(e).await {
        Ok((all, note)) => {
            let n = |f: &dyn Fn(&&SlackMessage) -> bool| all.iter().filter(|m| f(m)).count();
            println!("LIVE waiting for you: {} mentions, {} direct, {} in threads. Note: {note:?}", n(&|m| m.why == "mention"), n(&|m| m.why == "direct"), n(&|m| m.why == "thread"));
        }
        Err(why) => wrong.push(format!("list: {why}")),
    }
    let channels = tota_lib::integrations::slack_channels(e).await.unwrap_or_else(|why| {
        wrong.push(format!("channels: {why}"));
        vec![]
    });
    println!("LIVE channels: {}", channels.len());
    let mut kinds = vec![("mentions", String::new()), ("direct", String::new())];
    kinds.push(("", channels.iter().take(5).map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")));
    for (messages, channel) in kinds {
        let name = if messages.is_empty() { "channel" } else { messages };
        let r: Routine = serde_json::from_value(json!({ "id": name, "title": name, "enabled": true, "workspace": t.repo.display().to_string(), "mode": "ask", "instruction": "ECHO", "trigger": { "kind": "slack", "messages": messages, "channel": channel, "bots": true } })).unwrap();
        e.update_routines(|all| *all = vec![r]).unwrap();
        // Its first look only notes what is there.
        routines::tick(e).await;
        let first = e.routines().remove(0);
        let after_first = t.started(name).len();
        // As if one of them came in now. A direct message has to be a minute old, as its writer may still be typing.
        let old = |key: &String| messages != "direct" || key.rsplit(':').next().is_some_and(|ts| tota_lib::util::now_ms().saturating_sub(tota_lib::integrations::slack_time(ts)) > 60_000);
        let one = first.seen.iter().flatten().find(|k| old(k)).cloned();
        e.update_routines(|all| all[0].seen = first.seen.as_ref().map(|s| s.iter().filter(|k| Some(*k) != one.as_ref()).cloned().collect())).unwrap();
        routines::tick(e).await;
        let second = e.routines().remove(0);
        let after_second = t.started(name).len();
        let tried = routines::run_now(e, name).await;
        println!(
            "LIVE {name}: {} messages noted, {after_first} tasks after the first look, {after_second} after one is new, Run now: {}, errors: {:?} {:?}",
            first.seen.as_ref().map_or(0, Vec::len),
            match &tried { Ok(r) if r.source.is_some() => "on a message".into(), Ok(_) => "a try-out".into(), Err(why) => format!("failed: {why}") },
            first.last_error, second.last_error
        );
        if first.last_error.is_some() || second.last_error.is_some() || after_first != 0 || tried.is_err() || after_second != usize::from(one.is_some()) {
            wrong.push(name.into());
        }
    }
    for r in e.list_runs() {
        let done = t.done(&r.id).await;
        if done.status != Status::Done {
            wrong.push(format!("a task ended as {:?}", done.status));
        }
    }
    e.update_secrets(|s| *s = Default::default()).unwrap();
    e.kill_all();
    std::fs::remove_dir_all(t.repo.parent().unwrap()).unwrap();
    assert!(wrong.is_empty(), "{wrong:?}");
}
