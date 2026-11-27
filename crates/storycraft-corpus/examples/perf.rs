//! Performance baseline on the long document.
//! Run: `cargo run --release -p storycraft-corpus --example perf [runs] [scenes]`.

use std::time::{Duration, Instant};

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

fn main() {
    let mut args = std::env::args().skip(1);
    let runs: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(9);
    let scenes: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(220);
    let src = storycraft_corpus::long_doc::fountain(scenes);
    let script = scriptcraft_fountain::parse(&src);
    let layout = scriptcraft_layout::layout(&script);
    println!("document: {} bytes, {} paragraphs, {} script pages, median of {runs} runs", src.len(), script.paras.len(), layout.script_pages());
    println!("{:<18}{:>12}", "operation", "median (ms)");
    let rows: [(&str, Duration); 5] = [
        ("fountain parse", median(runs, || scriptcraft_fountain::parse(&src))),
        ("layout", median(runs, || scriptcraft_layout::layout(&script))),
        ("fountain write", median(runs, || scriptcraft_fountain::write(&script))),
        ("fdx write", median(runs, || scriptcraft_fdx::write(&script))),
        ("pdf export", median(runs, || scriptcraft_pdf::export(&script).map(|p| p.len()))),
    ];
    for (name, d) in rows {
        println!("{name:<18}{:>12.1}", d.as_secs_f64() * 1000.0);
    }
}
