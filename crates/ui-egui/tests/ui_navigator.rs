//! The Navigator's Scenes tab (SC-016b): scenes drag to reorder with an insertion line, a drop is one
//! guarded `outline.move`, a click selects without leaving Plan, and a search narrows the list.
//! Drags and clicks are real pointer events through the headless window.

use std::path::{Path, PathBuf};

use egui::{Event, Id, PointerButton, Pos2, Rect, pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::Mode;
use scriptcraft_ui_egui::{ScriptApp, View};
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nMARTA\nIt is late.\n\nINT. GARDEN - DAY\n\nBirds sing.\n\nEXT. STREET - DAY\n\nRain falls.\n\nJULIETTE\nWho goes there?\n\nINT. CELLAR - NIGHT\n\nA cold draught.\n";
const STALE: &str = "The scene is no longer where you picked it up: nothing was moved.";
const OBJECTIVE: &str = "What the main character of the scene wants";

fn harness(app: ScriptApp) -> Window {
    egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}

fn step(h: &mut Window, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-navigator-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window on `script` opened from a plain file; with two acts when `acts`. Outline positions:
/// `[ACT I, kitchen, garden, ACT II, street, cellar]` = 0..=5.
fn window_over(dir: &Path, script: &str, acts: bool) -> Window {
    let file = dir.join("play.fountain");
    std::fs::write(&file, script).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = Language::English;
    app.prefs.layout.inspector_open = true;
    let mut h = harness(app);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    if acts {
        h.state_mut().execute("structure.add", json!({"kind": "act", "title": "ACT I", "before": 0})).unwrap();
        h.state_mut().execute("structure.add", json!({"kind": "act", "title": "ACT II", "before": 2})).unwrap();
    }
    step(&mut h, 4);
    h
}

fn acts_window(name: &str) -> (Window, PathBuf) {
    let dir = scratch(name);
    (window_over(&dir, SCRIPT, true), dir)
}

fn project_window(dir: &Path) -> Window {
    let mut h = window_over(dir, SCRIPT, true);
    let root = dir.join("Play.storycraft");
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h
}

/// The Navigator rows of the last frame: (outline position, rectangle).
fn rows(h: &Window) -> Vec<(usize, Rect)> {
    h.ctx.data(|d| d.get_temp(Id::new("navigator-rows"))).unwrap_or_default()
}

fn row(h: &Window, position: usize) -> Rect {
    rows(h).into_iter().find(|(p, _)| *p == position).map(|(_, r)| r).unwrap_or_else(|| panic!("no Navigator row at outline position {position}"))
}

fn headings(h: &Window) -> Vec<String> {
    h.state().session.script.scenes().iter().map(|s| s.heading.clone()).collect()
}

fn scene_ids(h: &Window) -> Vec<String> {
    let s = &h.state().session;
    s.script.scenes().iter().map(|sc| s.scene_id_of(sc.para).unwrap().to_string()).collect()
}

/// The title of the act a scene sits under.
fn act_of(h: &Window, scene: usize) -> Option<String> {
    let s = &h.state().session.script;
    s.paras[s.scenes()[scene].para].structure.last().map(|p| p.title.clone())
}

fn depth(h: &Window) -> usize {
    h.state().session.undo_depth()
}

fn push(h: &mut Window, e: Event) {
    h.state_mut().synthetic.push(e);
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// Press at `from` and move to `to` in small steps, one frame each, keeping the button down.
fn begin_drag(h: &mut Window, from: Pos2, to: Pos2) {
    push(h, Event::PointerMoved(from));
    step(h, 1);
    push(h, button(from, true));
    step(h, 1);
    // A first nudge past egui's click distance, so the gesture is a drag.
    push(h, Event::PointerMoved(from + egui::vec2(14.0, 0.0)));
    step(h, 1);
    let from = from + egui::vec2(14.0, 0.0);
    for k in 1..=8 {
        push(h, Event::PointerMoved(from + (to - from) * (k as f32 / 8.0)));
        step(h, 1);
    }
}

fn end_drag(h: &mut Window, at: Pos2) {
    push(h, button(at, false));
    step(h, 3);
}

fn drag(h: &mut Window, from: Pos2, to: Pos2) {
    begin_drag(h, from, to);
    end_drag(h, to);
}

fn click(h: &mut Window, at: Pos2) {
    push(h, Event::PointerMoved(at));
    step(h, 1);
    push(h, button(at, true));
    step(h, 1);
    push(h, button(at, false));
    step(h, 3);
}

/// Where in a row the pointer grabs it: a point left of the page label, clear of the indent.
fn grab(r: Rect) -> Pos2 {
    pos2(r.left() + 60.0, r.center().y)
}

/// The pointer height that puts the insertion line in the gap before row `position`.
fn gap_before(h: &Window, position: usize) -> f32 {
    row(h, position).top() + 3.0
}

/// Drag the row at outline position `from` into the gap before the row at `gap`.
fn drag_to_gap(h: &mut Window, from: usize, gap: usize) {
    let start = grab(row(h, from));
    let to = pos2(start.x, gap_before(h, gap));
    drag(h, start, to);
}

fn caret_scene_id(h: &Window) -> String {
    let s = &h.state().session;
    let scene = s.script.scene_of(s.sel.focus.para).expect("the caret is in a scene");
    s.scene_id_of(s.script.scenes()[scene].para).unwrap().to_string()
}

fn escape() -> Event {
    Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

#[test]
fn dragging_a_navigator_row_reorders_and_one_undo_puts_it_back() {
    let (mut h, dir) = acts_window("reorder");
    let (ids, before) = (scene_ids(&h), depth(&h));
    let cellar = ids[3].clone();
    assert_eq!(rows(&h).len(), 6, "two acts and four scenes");

    // The cellar goes between the kitchen and the garden.
    drag_to_gap(&mut h, 5, 2);
    assert_eq!(headings(&h), ["INT. KITCHEN - NIGHT", "INT. CELLAR - NIGHT", "INT. GARDEN - DAY", "EXT. STREET - DAY"]);
    assert_eq!(scene_ids(&h), [ids[0].clone(), cellar.clone(), ids[1].clone(), ids[2].clone()], "ids travel with their scenes");
    assert_eq!(depth(&h), before + 1, "one drop is one undo step");
    assert_eq!(caret_scene_id(&h), cellar, "the caret follows the moved scene");

    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 2);
    assert_eq!(scene_ids(&h), ids);
    assert_eq!(depth(&h), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_drop_just_under_an_act_makes_the_scene_first_in_that_act() {
    let (mut h, dir) = acts_window("first-in-act");
    let ids = scene_ids(&h);
    assert_eq!((act_of(&h, 1).as_deref(), act_of(&h, 2).as_deref()), (None, Some("ACT II")), "the garden closes act I");

    // Just under the ACT II row, before the street.
    drag_to_gap(&mut h, 2, 4);
    assert_eq!(scene_ids(&h), ids, "the order of the scenes did not change: only the act they open did");
    assert_eq!(act_of(&h, 1).as_deref(), Some("ACT II"), "the garden now opens act II");
    assert_eq!(act_of(&h, 2), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_scene_moved_by_the_control_channel_mid_drag_aborts_the_drop() {
    let (mut h, dir) = acts_window("stale");
    let from = grab(row(&h, 5));
    let target = pos2(from.x, gap_before(&h, 2));
    begin_drag(&mut h, from, target);

    // An agent reorders the script while the author holds the cellar.
    h.state_mut().execute("scene.move", json!({"from": 0, "to": 3})).unwrap();
    step(&mut h, 2);
    let (order, depth_after_agent) = (scene_ids(&h), depth(&h));
    let target = pos2(from.x, gap_before(&h, 2));
    end_drag(&mut h, target);

    assert_eq!(scene_ids(&h), order, "nothing moved");
    assert_eq!(depth(&h), depth_after_agent, "and no step was recorded");
    assert_eq!(h.state().status_message(), Some(STALE));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dropping_on_the_same_slot_adds_no_undo_step() {
    let (mut h, dir) = acts_window("same-slot");
    // A real move first, so the drag works at all: that one is a step.
    let start = depth(&h);
    drag_to_gap(&mut h, 2, 1);
    assert_eq!((headings(&h)[0].as_str(), depth(&h)), ("INT. GARDEN - DAY", start + 1));
    let (ids, before, caret) = (scene_ids(&h), depth(&h), caret_scene_id(&h));
    let from = grab(row(&h, 2));
    // Just under the row's own centre and just above it: both are the slot it already has.
    for y in [row(&h, 2).center().y + 3.0, row(&h, 2).center().y - 3.0] {
        let to = pos2(from.x, y);
        drag(&mut h, from, to);
        assert_eq!((scene_ids(&h), depth(&h)), (ids.clone(), before), "dropped at y={y}");
        assert_eq!(caret_scene_id(&h), caret, "no command ran: not even the caret followed the dragged scene");
    }
    assert_eq!(h.state().status_message(), None, "a no-op drop says nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_navigator_click_in_plan_mode_selects_and_stays_in_plan() {
    let (mut h, dir) = acts_window("plan-click");
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    step(&mut h, 3);
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan);
    let street = scene_ids(&h)[2].clone();

    let at = grab(row(&h, 4));
    click(&mut h, at);
    assert_eq!(caret_scene_id(&h), street, "the street is selected");
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan, "and the window is still in Plan");
    assert_ne!(h.state().view, View::Page);

    // An act row selects too, and stays.
    let at = grab(row(&h, 0));
    click(&mut h, at);
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn after_a_drop_the_inspector_shows_the_moved_scene_sheet_and_notes() {
    let dir = scratch("inspector");
    let mut h = project_window(&dir);
    let cellar = scene_ids(&h)[3].clone();
    h.state_mut().execute("scene.setSheet", json!({"scene": cellar, "objective": "Find the key"})).unwrap();
    h.state_mut().execute("annotation.create", json!({"anchor": {"kind": "scene", "scene": cellar}, "text": "cellar-note"})).unwrap();
    h.state_mut().execute("scene.goto", json!({"index": 0})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.get_by_label(OBJECTIVE).accesskit_node().value().unwrap_or_default(), "", "the kitchen has no objective");

    // The cellar goes first in act I.
    drag_to_gap(&mut h, 5, 1);
    assert_eq!(headings(&h)[0], "INT. CELLAR - NIGHT");
    assert_eq!(h.get_by_label(OBJECTIVE).accesskit_node().value().unwrap_or_default(), "Find the key", "the Scene tab follows the moved scene");
    h.state_mut().inspector_tab = scriptcraft_ui_egui::shell::INSPECTOR_NOTES;
    step(&mut h, 3);
    assert!(h.query_by_label("cellar-note").is_some(), "its note went with it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn with_a_search_active_rows_do_not_drag() {
    let (mut h, dir) = acts_window("search");
    let (ids, before) = (scene_ids(&h), depth(&h));
    h.get_by_label("Search…").click();
    step(&mut h, 2);
    push(&mut h, Event::Text("garden".into()));
    step(&mut h, 3);
    let shown = rows(&h);
    assert_eq!(shown.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [0, 2], "the garden and the act above it");

    let from = grab(row(&h, 2));
    let above = pos2(from.x, gap_before(&h, 0));
    drag(&mut h, from, above);
    assert_eq!((scene_ids(&h), depth(&h)), (ids.clone(), before), "a narrowed list does not rearrange");

    // Emptied with Esc, the same gesture moves the scene.
    h.get_by_label("Search…").click();
    push(&mut h, escape());
    step(&mut h, 3);
    assert_eq!(rows(&h).len(), 6);
    drag_to_gap(&mut h, 2, 1);
    assert_eq!(headings(&h)[0], "INT. GARDEN - DAY");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_project_a_drag_works_and_the_scene_tab_keeps_its_project_hint() {
    let (mut h, dir) = acts_window("plain");
    assert!(h.state().session.project_root().is_none());
    let before = depth(&h);
    drag_to_gap(&mut h, 5, 1);
    assert_eq!(headings(&h)[0], "INT. CELLAR - NIGHT");
    assert_eq!(depth(&h), before + 1);
    assert!(h.query_by_label_contains("is kept in an enriched project").is_some(), "the Scene tab still says what a project adds");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn escape_and_a_drop_outside_the_list_cancel_the_drag() {
    let (mut h, dir) = acts_window("cancel");
    let (ids, before) = (scene_ids(&h), depth(&h));
    let from = grab(row(&h, 5));
    let target = pos2(from.x, gap_before(&h, 2));

    begin_drag(&mut h, from, target);
    push(&mut h, escape());
    step(&mut h, 1);
    end_drag(&mut h, target);
    assert_eq!((scene_ids(&h), depth(&h)), (ids.clone(), before), "Esc cancels");

    // Released over the page, far from the Navigator.
    begin_drag(&mut h, from, target);
    end_drag(&mut h, pos2(700.0, 300.0));
    assert_eq!((scene_ids(&h), depth(&h)), (ids, before), "a drop outside the list cancels");
    assert_eq!(h.state().status_message(), None);

    // The same gesture, left alone, does move the scene.
    drag_to_gap(&mut h, 5, 1);
    assert_eq!(depth(&h), before + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_list_scrolls_while_the_pointer_holds_a_scene_near_its_edge() {
    let dir = scratch("scroll");
    let long: String = (1..=40).map(|n| format!("INT. ROOM {n:02} - DAY\n\nSomething happens.\n\n")).collect();
    let mut h = window_over(&dir, &long, false);
    let first = row(&h, 0).top();
    let from = grab(row(&h, 0));
    let near_bottom = pos2(from.x, 770.0);
    begin_drag(&mut h, from, near_bottom);
    step(&mut h, 12);
    let scrolled = row(&h, 0).top();
    end_drag(&mut h, near_bottom);
    assert!(scrolled < first - 20.0, "the first row moved up: {first} -> {scrolled}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_drag_works_beside_a_split_pane() {
    let (mut h, dir) = acts_window("split");
    h.state_mut().execute("ui.split", json!({})).unwrap();
    step(&mut h, 3);
    let ids = scene_ids(&h);
    drag_to_gap(&mut h, 5, 1);
    assert_eq!(scene_ids(&h)[0], ids[3]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_search_reads_headings_numbers_summaries_tags_and_cue_names_without_case_or_accents() {
    let dir = scratch("fields");
    let mut h = window_over(&dir, SCRIPT, false);
    h.state_mut().execute("scene.setSummary", json!({"index": 1, "summary": "Les oiseaux chantent à l’été"})).unwrap();
    h.state_mut().execute("scene.setTags", json!({"index": 3, "tags": "flashback"})).unwrap();
    step(&mut h, 3);
    let found = |h: &mut Window, query: &str| -> Vec<usize> {
        h.state_mut().nav_search = query.to_string();
        step(h, 3);
        rows(h).iter().map(|(p, _)| *p).collect()
    };
    assert_eq!(found(&mut h, "KITCHEN"), [0], "heading, any case");
    assert_eq!(found(&mut h, "marta"), [0], "a cue name that is not in the heading");
    assert_eq!(found(&mut h, "JULIETTE"), [2], "the cue of the third scene");
    assert_eq!(found(&mut h, "ETE"), [1], "summary, accent folded");
    assert_eq!(found(&mut h, "été"), [1], "summary, accent typed");
    assert_eq!(found(&mut h, "flash"), [3], "tag");
    assert_eq!(found(&mut h, "2"), [1], "scene number");
    assert_eq!(found(&mut h, "day  street"), [2], "every word must be found");
    assert_eq!(found(&mut h, "zzz"), Vec::<usize>::new());
    assert!(h.query_by_label_contains("No scene matches").is_some(), "an empty answer says so");
    let _ = std::fs::remove_dir_all(&dir);
}
