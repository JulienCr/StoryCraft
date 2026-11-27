//! SC-004: what the identity completion costs on a 200 000-paragraph script.
//! Run: `cargo run --release -p storycraft-corpus --example identity_complete_bench [runs]`.

use std::time::{Duration, Instant};

use scriptcraft_doc::{Element, MAX_PARAS, Pos, Script};
use scriptcraft_engine::{Selection, Session};
use serde_json::json;
use storycraft_identity::{Cause, Identity};

fn big_script() -> Script {
    let base = scriptcraft_fountain::parse(&storycraft_corpus::long_doc::fountain(220));
    let mut s = base.clone();
    while s.paras.len() < MAX_PARAS - 10 {
        let take = (MAX_PARAS - 10 - s.paras.len()).min(base.paras.len());
        s.paras.extend(base.paras.iter().take(take).cloned());
    }
    s
}

fn median(mut v: Vec<Duration>) -> f64 {
    v.sort();
    v[v.len() / 2].as_secs_f64() * 1000.0
}

/// Time `complete` alone over `runs` edits, each applied to the result of the previous one.
fn complete_cost(script: &Script, runs: usize, mut edit: impl FnMut(&mut Script, usize)) -> f64 {
    let mut cur = script.clone();
    let mut id = Identity::new();
    id.open(&mut cur);
    let mut times = Vec::new();
    for i in 0..runs {
        let mut old = cur;
        let mut new = old.clone();
        edit(&mut new, i);
        let t = Instant::now();
        id.complete(&mut old, &mut new, Cause::Command);
        times.push(t.elapsed());
        cur = new;
    }
    median(times)
}

fn main() {
    let runs: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(21);
    let script = big_script();
    let n = script.paras.len();
    println!("paragraphs: {n}, median of {runs} runs (ms)");

    let mut s = script.clone();
    let t = Instant::now();
    Identity::new().open(&mut s);
    println!("open (stamp every paragraph, one time) {:>8.2}", t.elapsed().as_secs_f64() * 1000.0);

    let mid = n / 2;
    println!(
        "complete, typing in one paragraph      {:>8.2}",
        complete_cost(&s, runs, |new, i| new.paras[mid].text.push(char::from(b'a' + (i % 26) as u8)))
    );
    println!(
        "complete, Enter in the middle          {:>8.2}",
        complete_cost(&s, runs, |new, _| {
            new.split(Pos::new(mid, 1), Element::Action).ok();
        })
    );
    println!(
        "complete, join of two paragraphs       {:>8.2}",
        complete_cost(&s, runs, |new, _| {
            new.delete_range(Pos::new(mid, 0), Pos::new(mid + 1, 0));
        })
    );
    println!(
        "complete, scene move across 200 scenes {:>8.2}",
        complete_cost(&s, runs.min(7), |new, i| {
            new.move_scene(100 + i % 2, 300 - i % 2).ok();
        })
    );
    println!(
        "complete, 200-paragraph paste          {:>8.2}",
        complete_cost(&s, runs.min(7), |new, _| {
            let copy: Vec<_> = new.paras[mid..mid + 200]
                .iter()
                .map(|p| {
                    let mut p = p.clone();
                    p.id = None;
                    p
                })
                .collect();
            new.paras.splice(mid..mid, copy);
        })
    );

    let mut session = Session::new(s);
    session.sel = Selection::caret(Pos::new(mid, 0));
    let mut typing = Vec::new();
    let mut enter = Vec::new();
    for _ in 0..runs {
        let t = Instant::now();
        session.run("text.insert", &json!({"text": "x"})).unwrap();
        typing.push(t.elapsed());
    }
    for _ in 0..runs.min(7) {
        let t = Instant::now();
        session.run("text.enter", &json!({})).unwrap();
        enter.push(t.elapsed());
    }
    println!("Session::run text.insert (whole command) {:>6.2}", median(typing));
    println!("Session::run text.enter (whole command)  {:>6.2}", median(enter));
}
