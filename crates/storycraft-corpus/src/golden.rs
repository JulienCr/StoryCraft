//! Golden-file comparison. Set `UPDATE_GOLDEN=1` to (re)write the files under `golden/`.

use std::path::PathBuf;

/// Render invisible and non-ASCII-whitespace characters as `\u{..}` so diffs stay readable.
pub fn visible(line: &str) -> String {
    let mut out = String::new();
    for c in line.chars() {
        match c {
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() || c.is_whitespace() && c != ' ' || matches!(c, '\u{200b}'..='\u{200f}' | '\u{feff}' | '\u{0300}'..='\u{036f}') => {
                out.push_str(&format!("\\u{{{:04X}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    if line.ends_with(' ') {
        out.push_str("<EOL-SPACE>");
    }
    out
}

/// Line diff of `a` against `b`: `-N text` for lines only in `a`, `+N text` for lines only in `b`.
/// Returns an empty string when the two are identical.
pub fn line_diff(a: &str, b: &str) -> String {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.split('\n').collect(), b.split('\n').collect());
    let (n, m) = (x.len(), y.len());
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if x[i] == y[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, String::new());
    while i < n || j < m {
        if i < n && j < m && x[i] == y[j] {
            i += 1;
            j += 1;
        } else if j >= m || (i < n && lcs[i + 1][j] >= lcs[i][j + 1]) {
            out.push_str(&format!("-{} {}\n", i + 1, visible(x[i])));
            i += 1;
        } else {
            out.push_str(&format!("+{} {}\n", j + 1, visible(y[j])));
            j += 1;
        }
    }
    out
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("golden").join(name)
}

/// Compare `actual` with `golden/<name>`; panics with a diff on mismatch.
pub fn check(name: &str, actual: &str) {
    assert!(!actual.contains('\r'), "golden {name}: output must be LF-only");
    let p = path(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v != "0") {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).expect("create golden dir");
        }
        std::fs::write(&p, actual).expect("write golden");
        return;
    }
    let expected = std::fs::read_to_string(&p)
        .unwrap_or_else(|_| panic!("golden {name} is missing; run with UPDATE_GOLDEN=1 to create it"))
        .replace("\r\n", "\n");
    if expected != actual {
        panic!("golden {name} differs (- expected, + actual); run with UPDATE_GOLDEN=1 to accept:\n{}", line_diff(&expected, actual));
    }
}
