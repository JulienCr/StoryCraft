//! Fountain emphasis: `*italic*`, `**bold**`, `***bold italic***`, `_underline_`; `\*` and `\_`
//! are literal. An opening marker with no matching closer later in the paragraph is literal.

use scriptcraft_doc::Para;
pub use scriptcraft_doc::emphasis::parse;

/// Re-read a paragraph's text as Fountain emphasis (other fields kept).
pub fn apply(p: &mut Para) {
    let runs = parse(&p.text);
    let q = Para::styled(p.element, &runs);
    p.text = q.text;
    p.spans = q.spans;
}

fn escape(s: &str) -> String {
    s.replace('*', "\\*").replace('_', "\\_")
}

/// A paragraph's text with emphasis markers and escapes.
pub fn write(p: &Para) -> String {
    let mut out = String::new();
    for (t, st) in p.runs() {
        if t.is_empty() {
            continue;
        }
        // Markers hug the text: surrounding spaces go outside them.
        let core = t.trim();
        let (lead, trail) = (&t[..t.len() - t.trim_start().len()], &t[t.trim_end().len()..]);
        if core.is_empty() || st.is_plain() {
            out.push_str(&escape(t));
            continue;
        }
        let stars = match (st.bold, st.italic) {
            (true, true) => "***",
            (true, false) => "**",
            (false, true) => "*",
            _ => "",
        };
        let u = if st.underline { "_" } else { "" };
        out.push_str(&format!("{lead}{u}{stars}{}{stars}{u}{trail}", escape(core)));
    }
    out
}
