//! SC-004a compatibility gate, condition 1: the autosave file (`persist::write_recovery`) with and
//! without paragraph ids.

use scriptcraft_doc::{BlockId, Script};
use scriptcraft_ui_egui::persist::{RECOVERY, read_recovery, write_recovery};

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sc004a-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn stamped(base: u128) -> Script {
    let mut s = Script::from_paras(
        ["INT. A - DAY", "Hello.", "MARGO", "Bye."]
            .iter()
            .enumerate()
            .map(|(i, t)| {
                scriptcraft_doc::Para::new(if i == 0 { scriptcraft_doc::Element::SceneHeading } else { scriptcraft_doc::Element::Action }, *t)
            })
            .collect(),
    )
    .unwrap();
    for (i, p) in s.paras.iter_mut().enumerate() {
        p.id = Some(BlockId(base + i as u128));
    }
    s
}

#[test]
fn recovery_file_keeps_ids_through_write_and_read() {
    let dir = scratch("ids");
    let s = stamped(0x0190_0000_0000_7000_8000_0000_0000_0100);
    write_recovery(&dir, None, &s).unwrap();
    let r = read_recovery(&dir).expect("the recovery file reads back");
    assert_eq!(r.script, s);
    assert_eq!(r.script.paras.iter().map(|p| p.id).collect::<Vec<_>>(), s.paras.iter().map(|p| p.id).collect::<Vec<_>>());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recovery_file_without_ids_has_no_id_key_and_reads_back_identically() {
    let dir = scratch("none");
    let mut s = stamped(1);
    for p in &mut s.paras {
        p.id = None;
    }
    write_recovery(&dir, None, &s).unwrap();
    let raw = std::fs::read_to_string(dir.join(RECOVERY)).unwrap();
    assert!(!raw.contains("\"id\""), "{raw}");
    assert_eq!(read_recovery(&dir).expect("reads").script, s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_recovery_file_written_before_the_field_existed_still_reads() {
    let dir = scratch("legacy");
    std::fs::create_dir_all(&dir).unwrap();
    let legacy = r#"{"path":null,"saved_at":1,"script":{"title":{},"paras":[{"element":"sceneHeading","text":"INT. A - DAY"},{"element":"action","text":"Hello."}]}}"#;
    std::fs::write(dir.join(RECOVERY), legacy).unwrap();
    let r = read_recovery(&dir).expect("legacy file reads");
    assert_eq!(r.script.paras.len(), 2);
    assert!(r.script.paras.iter().all(|p| p.id.is_none()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// One malformed id does not cost the autosave: the paragraph loads without an id.
#[test]
fn one_malformed_id_does_not_make_the_recovery_file_unreadable() {
    let dir = scratch("bad");
    std::fs::create_dir_all(&dir).unwrap();
    let bad = r#"{"path":null,"saved_at":1,"script":{"title":{},"paras":[{"element":"action","text":"Hello.","id":"oops"}]}}"#;
    std::fs::write(dir.join(RECOVERY), bad).unwrap();
    let r = read_recovery(&dir).expect("the file still reads");
    assert_eq!((r.script.paras.len(), r.script.paras[0].id), (1, None));
    let _ = std::fs::remove_dir_all(&dir);
}
