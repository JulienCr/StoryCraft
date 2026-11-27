//! Cost of `open` and of a one-paragraph `save` on the SC-002 long document.
//! Run: `cargo run --release -p storycraft-fountain-src --example perf [runs] [scenes]`.

use std::time::{Duration, Instant};

use scriptcraft_fountain::{parse, write};
use storycraft_fountain_src::{SaveOutcome, SourceDoc};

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

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn main() {
    let mut args = std::env::args().skip(1);
    let runs: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(9);
    let scenes: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(220);
    let src = storycraft_corpus::long_doc::fountain(scenes);
    let crlf = storycraft_corpus::with_crlf(&src);
    let script = parse(&src);
    println!("document: {} bytes, {} paragraphs, median of {runs} runs", src.len(), script.paras.len());
    println!("{:<34}{:>12}", "operation", "median (ms)");
    println!("{:<34}{:>12.2}", "upstream parse (reference)", ms(median(runs, || parse(&src))));
    println!("{:<34}{:>12.2}", "upstream write (reference)", ms(median(runs, || write(&script))));
    println!("{:<34}{:>12.2}", "open (index + hashes)", ms(median(runs, || SourceDoc::open(src.as_bytes()))));
    println!("{:<34}{:>12.2}", "open, CRLF", ms(median(runs, || SourceDoc::open(crlf.as_bytes()))));
    let doc = SourceDoc::open(src.as_bytes()).expect("UTF-8");
    let mut edited = doc.script().clone();
    let mid = edited.paras.len() / 2;
    let suffix = if edited.paras[mid].element.uppercase() { " EDITED" } else { " edited" };
    edited.paras[mid].text.push_str(suffix);
    let outcome = doc.save(&edited);
    let SaveOutcome::Patched { bytes, rewritten_blocks, .. } = &outcome else {
        let why = if let SaveOutcome::Fallback { reason, .. } = &outcome { format!("{reason:?}") } else { "not patched".into() };
        panic!("expected a patch for {:?} {:?}: {why}", edited.paras[mid].element, edited.paras[mid].text)
    };
    println!("patch: {} blocks rewritten, {} bytes in, {} bytes out", rewritten_blocks.len(), src.len(), bytes.len());
    println!("{:<34}{:>12.2}", "save, one paragraph edited", ms(median(runs, || doc.save(&edited))));
    println!("{:<34}{:>12.2}", "save, nothing changed", ms(median(runs, || doc.save(doc.script()))));
    let mut first = doc.script().clone();
    first.paras[1].text.push_str(" EDITED");
    println!("{:<34}{:>12.2}", "save, first paragraph edited", ms(median(runs, || doc.save(&first))));
}
