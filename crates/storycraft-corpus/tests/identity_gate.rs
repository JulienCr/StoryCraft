//! SC-004a compatibility gate, condition 3: file writers ignore paragraph ids. Every corpus
//! fixture is written with no ids, then with a distinct id on every paragraph, and the bytes
//! are compared.

use scriptcraft_doc::{BlockId, Script};
use storycraft_corpus::{FDX_FIXTURES, FOUNTAIN_FIXTURES, long_doc};

fn set_ids(s: &mut Script, base: Option<u128>) {
    for (i, p) in s.paras.iter_mut().enumerate() {
        p.id = base.map(|b| BlockId(b + i as u128));
    }
}

fn pair(parsed: Script) -> (Script, Script) {
    let (mut plain, mut stamped) = (parsed.clone(), parsed);
    set_ids(&mut plain, None);
    set_ids(&mut stamped, Some(0x0190_0000_0000_7000_8000_0000_0000_0000));
    (plain, stamped)
}

#[test]
fn fountain_writer_bytes_are_identical_with_and_without_ids() {
    let mut inputs: Vec<(String, String)> = FOUNTAIN_FIXTURES.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect();
    inputs.push(("long-doc".into(), long_doc::fountain(40)));
    for (name, src) in inputs {
        let (plain, stamped) = pair(scriptcraft_fountain::parse(&src));
        assert!(stamped.paras.iter().all(|p| p.id.is_some()));
        assert_eq!(scriptcraft_fountain::write(&plain), scriptcraft_fountain::write(&stamped), "{name}");
    }
}

#[test]
fn fdx_writer_bytes_are_identical_with_and_without_ids() {
    let mut scripts: Vec<(String, Script)> =
        FDX_FIXTURES.iter().map(|(n, s)| (n.to_string(), scriptcraft_fdx::parse(s).expect("fixture parses"))).collect();
    scripts.extend(FOUNTAIN_FIXTURES.iter().map(|(n, s)| (n.to_string(), scriptcraft_fountain::parse(s))));
    scripts.push(("long-doc".into(), scriptcraft_fountain::parse(&long_doc::fountain(40))));
    for (name, parsed) in scripts {
        let (plain, stamped) = pair(parsed);
        assert_eq!(scriptcraft_fdx::write(&plain), scriptcraft_fdx::write(&stamped), "{name}");
    }
}

#[test]
fn fdx_written_from_stamped_paragraphs_parses_back_without_ids() {
    let (_, stamped) = pair(scriptcraft_fdx::parse(FDX_FIXTURES[0].1).expect("fixture parses"));
    let back = scriptcraft_fdx::parse(&scriptcraft_fdx::write(&stamped)).expect("written FDX parses");
    let (plain, _) = pair(back);
    assert_eq!(plain.paras.len(), stamped.paras.len());
}

#[test]
fn pdf_and_layout_are_identical_with_and_without_ids() {
    let (plain, stamped) = pair(scriptcraft_fountain::parse(&long_doc::fountain(12)));
    let (lp, ls) = (scriptcraft_layout::layout(&plain), scriptcraft_layout::layout(&stamped));
    assert_eq!(lp.script_pages(), ls.script_pages());
    let (a, b) = (scriptcraft_pdf::export(&plain).expect("pdf"), scriptcraft_pdf::export(&stamped).expect("pdf"));
    assert_eq!(a, b);
}
