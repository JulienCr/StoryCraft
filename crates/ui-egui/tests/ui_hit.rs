//! A mouse click on the page never leaves the caret inside a grapheme cluster.

use egui::{Event, PointerButton, Pos2, vec2};
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use serde_json::json;

fn step(h: &mut egui_kittest::Harness<'static, ScriptApp>, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn press(h: &mut egui_kittest::Harness<'static, ScriptApp>, at: Pos2, down: bool) {
    let m = egui::Modifiers::default();
    h.state_mut().synthetic.push(Event::PointerMoved(at));
    h.state_mut().synthetic.push(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: m });
    step(h, 2);
}

#[test]
fn click_inside_a_cluster_snaps_to_a_boundary() {
    let mut a = ScriptApp::new(Session::sample());
    a.dialogs = false;
    a.canvas.blink = false;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1400.0, 860.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    step(&mut h, 4);
    let fam = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    h.state_mut().execute("caret.set", json!({"para": 0, "off": 0})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": format!("a{fam}b")})).unwrap();
    step(&mut h, 3);
    let (start, end) = (1, 1 + fam.len());
    let layout = h.state_mut().session.view_layout();
    let c0 = layout.caret(scriptcraft_doc::Pos::new(0, start)).unwrap();
    let c1 = layout.caret(scriptcraft_doc::Pos::new(0, end)).unwrap();
    let z = h.state().canvas.zoom;
    let origin = h.state().canvas.page_rects[c0.page].min;
    for frac in [0.2, 0.4, 0.6, 0.8] {
        let at = origin + vec2(c0.x + (c1.x - c0.x) * frac, c0.y + 6.0) * z;
        press(&mut h, at, true);
        press(&mut h, at, false);
        let off = h.state().session.sel.focus.off;
        assert!(off == start || off == end, "frac {frac}: caret at {off}, inside the cluster");
    }
}
