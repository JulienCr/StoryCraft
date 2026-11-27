//! Stable textual form of a [`Script`], for semantic comparison and golden files.

use crate::golden::visible;
use scriptcraft_doc::{Element, Script};
use std::fmt::Write;

/// Every paragraph as `sN | Kind | text`, then its notable fields, in document order.
pub fn semantic(script: &Script) -> String {
    let mut out = String::new();
    let t = &script.title;
    let _ = writeln!(
        out,
        "title: {:?} | credit: {:?} | author: {:?} | draftDate: {:?} | contact: {:?}",
        t.title, t.credit, t.author, t.draft_date, t.contact
    );
    let _ = writeln!(out, "paras: {} | scenes: {}", script.paras.len(), script.scenes().len());
    let mut scene: Option<usize> = None;
    for (i, p) in script.paras.iter().enumerate() {
        if p.element == Element::SceneHeading {
            scene = Some(scene.map_or(0, |s| s + 1));
        }
        let s = scene.map_or("-".to_string(), |s| s.to_string());
        let _ = writeln!(out, "{i:03} s{s} {:?} {}", p.element, visible(&p.text));
        for sp in &p.structure {
            let _ = writeln!(out, "      structure {:?} {} | summary {}", sp.kind, visible(&sp.title), visible(&sp.summary));
        }
        if !p.summary.is_empty() {
            let _ = writeln!(out, "      summary {}", visible(&p.summary));
        }
        if p.dual {
            let _ = writeln!(out, "      dual");
        }
        if let Some(n) = &p.scene_number {
            let _ = writeln!(out, "      sceneNumber {n}");
        }
        if p.omitted {
            let _ = writeln!(out, "      omitted");
        }
        for sp in &p.spans {
            let st = sp.style;
            let _ = writeln!(out, "      span {}..{} b={} i={} u={}", sp.start, sp.end, st.bold, st.italic, st.underline);
        }
        for n in &p.notes {
            let _ = writeln!(out, "      note {}..{} {}", n.start, n.end, visible(&n.text));
        }
    }
    for sp in &script.structure_tail {
        let _ = writeln!(out, "tail structure {:?} {}", sp.kind, visible(&sp.title));
    }
    out
}

/// Scene headings with their paragraph count, for coarse comparisons across formats.
pub fn outline(script: &Script) -> String {
    script.scenes().iter().map(|s| format!("{} ({} paras)\n", visible(&s.heading), s.end - s.para)).collect()
}
