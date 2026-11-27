//! SC-004a gate, condition 5: what a paragraph id costs on a 200 000-paragraph script.
//! Run: `cargo run --release -p storycraft-corpus --example identity_clone_bench [runs]`.
//! Only the regions fenced by the `ID` marker comments mention the field: delete them to run
//! the same program on a tree where `Para` has no id.

use std::time::{Duration, Instant};

use scriptcraft_doc::{MAX_PARAS, Script};
use scriptcraft_engine::Session;
use serde_json::json;

fn median<T>(runs: usize, mut f: impl FnMut() -> T) -> Duration {
    let mut times: Vec<Duration> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(f());
            t.elapsed()
        })
        .collect();
    times.sort();
    times[times.len() / 2]
}

fn big_script() -> Script {
    let base = scriptcraft_fountain::parse(&storycraft_corpus::long_doc::fountain(220));
    let mut s = base.clone();
    while s.paras.len() < MAX_PARAS {
        let take = (MAX_PARAS - s.paras.len()).min(base.paras.len());
        s.paras.extend(base.paras.iter().take(take).cloned());
    }
    s
}

// ID-BEGIN
fn set_ids(s: &mut Script, stamped: bool) {
    for (i, p) in s.paras.iter_mut().enumerate() {
        p.id = stamped.then(|| scriptcraft_doc::BlockId(0x0190_0000_0000_7000_8000_0000_0000_0000 + i as u128));
    }
}
// ID-END

fn measure(mut script: Script, runs: usize) -> [f64; 5] {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let n = script.paras.len();
    let clone = median(runs, || script.clone());
    let copy = script.clone();
    let eq = median(runs, || script == copy);
    drop(copy);
    let mut s = Session::new(std::mem::take(&mut script));
    s.sel = scriptcraft_engine::Selection::caret(scriptcraft_doc::Pos::new(n - 10, 0));
    let typing = median(runs, || s.run("text.insert", &json!({"text": "x"})).is_ok());
    let enter = median(runs.min(5), || s.run("text.enter", &json!({})).is_ok());
    let undo = median(runs.min(5), || s.run("edit.undo", &json!({})).is_ok());
    [ms(clone), ms(eq), ms(typing), ms(enter), ms(undo)]
}

fn main() {
    let runs: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(11);
    let plain = big_script();
    let mut variants = vec![("none", plain.clone())];
    // ID-BEGIN
    variants.clear();
    for (label, stamped) in [("none", false), ("on every Para", true)] {
        let mut s = plain.clone();
        set_ids(&mut s, stamped);
        variants.push((label, s));
    }
    println!("size_of::<Option<BlockId>>() = {} bytes", std::mem::size_of::<Option<scriptcraft_doc::BlockId>>());
    // ID-END
    println!("paragraphs: {}, median of {runs} runs (ms)", plain.paras.len());
    println!("size_of::<Para>() = {} bytes, align {}", std::mem::size_of::<scriptcraft_doc::Para>(), std::mem::align_of::<scriptcraft_doc::Para>());
    println!("{:<14}{:>10}{:>10}{:>12}{:>12}{:>12}", "ids", "clone", "== clone", "text.insert", "text.enter", "edit.undo");
    for (label, script) in variants {
        let [a, b, c, d, e] = measure(script, runs);
        println!("{label:<14}{a:>10.2}{b:>10.2}{c:>12.2}{d:>12.2}{e:>12.2}");
    }
}
