//! Every order in which four tasks can ask each other something, and answer. What decides is the real code of `threads`.

use super::*;
use stateright::{Checker, Model, Property};
use std::collections::{BTreeSet, HashMap};
use tota_lib::threads;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct State {
    works: Vec<bool>,
    report_to: Vec<Vec<usize>>,
    /// Tasks that ended and tell others about it, one after the other. None: it has not looked yet whom to tell.
    telling: Vec<(usize, Option<Vec<usize>>)>,
    /// Questions without an answer: who asked, and whom.
    open: BTreeSet<(usize, usize)>,
    left: u8,
    early: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Act {
    Ask(usize, usize),
    End(usize),
    /// The nth that ended looks whom to tell, and tells one of them at a time.
    Look(usize),
    Tell(usize),
}

struct Talk {
    asks: u8,
    /// Each asks only those after it, so nobody waits in a circle.
    down: bool,
}

/// Three can wait for each other in a circle, and one more for one of them.
const N: usize = 4;

fn id(i: usize) -> String {
    format!("t{i}")
}

fn index(id: &str) -> usize {
    id[1..].parse().unwrap()
}

fn run(s: &State, i: usize) -> Run {
    static BLANK: std::sync::LazyLock<Run> = std::sync::LazyLock::new(|| serde_json::from_value(json!({ "id": "", "title": "", "mode": "ask", "workspace": "", "status": "done", "createdAt": 0, "updatedAt": 0 })).unwrap());
    let status = if s.works[i] { Status::Running } else { Status::Done };
    Run { id: id(i), status, report_to: s.report_to[i].iter().map(|t| id(*t)).collect(), ..BLANK.clone() }
}

fn runs(s: &State) -> HashMap<String, Run> {
    (0..N).map(|i| (id(i), run(s, i))).collect()
}

fn list(r: &Run) -> Vec<usize> {
    r.report_to.iter().map(|t| index(t)).collect()
}

/// Whether an answer to one task has to come from the other, directly or through more of them.
fn needs(open: &BTreeSet<(usize, usize)>, one: usize, other: usize) -> bool {
    let mut met = BTreeSet::from([one]);
    while let Some((_, b)) = open.iter().find(|(a, b)| met.contains(a) && !met.contains(b)) {
        met.insert(*b);
    }
    met.contains(&other)
}

impl Model for Talk {
    type State = State;
    type Action = Act;

    fn init_states(&self) -> Vec<State> {
        vec![State { works: (0..N).map(|i| i == 0).collect(), report_to: vec![vec![]; N], telling: vec![], open: BTreeSet::new(), left: self.asks, early: false }]
    }

    fn actions(&self, s: &State, acts: &mut Vec<Act>) {
        for i in 0..N {
            acts.extend((0..N).filter(|j| *j != i && (!self.down || i < *j)).map(|j| Act::Ask(i, j)));
            acts.push(Act::End(i));
        }
        acts.extend((0..s.telling.len()).flat_map(|n| [Act::Look(n), Act::Tell(n)]));
    }

    fn next_state(&self, last: &State, act: Act) -> Option<State> {
        let mut s = last.clone();
        match act {
            Act::Ask(a, b) => {
                if !s.works[a] || s.left == 0 {
                    return None;
                }
                s.left -= 1;
                s.works[b] = true;
                // Who waits for this task gets its answer that way.
                if !s.report_to[a].contains(&b) {
                    s.open.insert((a, b));
                }
                let mut all = runs(last);
                let from = all[&id(a)].clone();
                threads::asked(&from, all.get_mut(&id(b)).unwrap());
                s.report_to[b] = list(&all[&id(b)]);
            }
            Act::End(a) => {
                if !s.works[a] {
                    return None;
                }
                s.works[a] = false;
                s.telling.push((a, None));
            }
            Act::Look(n) => {
                if s.telling.get(n)?.1.is_some() {
                    return None;
                }
                let to: Vec<usize> = threads::reports(&runs(last), &id(s.telling[n].0)).iter().map(|t| index(t)).collect();
                if to.is_empty() {
                    s.telling.remove(n);
                } else {
                    s.telling[n].1 = Some(to);
                }
            }
            Act::Tell(n) => {
                let who = s.telling.get(n)?.0;
                // One after the other, in the order of `reports`.
                let to = s.telling[n].1.as_mut().filter(|t| !t.is_empty())?.remove(0);
                // As it is now, like `Engine::bring`.
                if threads::reports(&runs(last), &id(who)).contains(&id(to)) {
                    // Whether it speaks for others that it has not heard from. Only to someone they wait for it can, or all would wait forever.
                    s.early |= s.open.iter().any(|(a, _)| *a == who) && !needs(&s.open, who, to);
                    s.works[to] = true;
                    s.open.remove(&(to, who));
                    s.report_to[who].retain(|t| *t != to);
                }
                if s.telling[n].1.as_ref().is_some_and(Vec::is_empty) {
                    s.telling.remove(n);
                }
            }
        }
        s.telling.sort();
        Some(s)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("whoever asked hears the answer", |_, s: &State| !(s.telling.is_empty() && s.works.iter().all(|w| !w)) || s.open.is_empty()),
            Property::always("nobody is waited for once all is quiet", |_, s: &State| !(s.telling.is_empty() && s.works.iter().all(|w| !w)) || s.report_to.iter().all(Vec::is_empty)),
            Property::always("nobody reports before those it asked", |_, s: &State| !s.early),
            Property::sometimes("all asks are used", |_, s: &State| s.left == 0 && s.open.is_empty()),
        ]
    }
}

fn check(asks: u8, down: bool) {
    let done = Talk { asks, down }.checker().threads(4).spawn_bfs().join();
    println!("{asks} questions: {} states", done.unique_state_count());
    done.assert_properties();
}

#[test]
fn everyone_hears_an_answer_whatever_the_order() {
    check(4, false);
}

#[test]
fn nobody_speaks_for_others_too_early() {
    check(5, true);
}
