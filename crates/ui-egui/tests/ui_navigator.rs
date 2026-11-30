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
fn a_click_from_a_screen_that_shows_no_scene_opens_the_page() {
    let (mut h, dir) = acts_window("placeholder");
    h.state_mut().execute("ui.mode", json!({"mode": "rehearsal"})).unwrap();
    step(&mut h, 3);
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Rehearsal);
    let at = grab(row(&h, 4));
    click(&mut h, at);
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Writing, "the placeholder gives way to the page");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Five scenes with the same heading and the same content: only their ids tell them apart.
const TWINS: &str = "INT. GARDEN - DAY

Birds.

INT. GARDEN - DAY

Birds.

INT. GARDEN - DAY

Birds.

INT. GARDEN - DAY

Birds.

INT. GARDEN - DAY

Birds.
";

/// What the Inspector's Scene tab shows in the objective field.
fn objective_shown(h: &mut Window) -> String {
    h.state_mut().inspector_tab = scriptcraft_ui_egui::shell::INSPECTOR_SCENE;
    step(h, 3);
    h.get_by_label(OBJECTIVE).accesskit_node().value().unwrap_or_default().to_string()
}

#[test]
fn after_a_drop_undo_and_redo_the_inspector_shows_the_moved_twin_sheet() {
    let dir = scratch("inspector");
    let mut h = window_over(&dir, TWINS, false);
    let root = dir.join("Play.storycraft");
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    let twin = scene_ids(&h)[3].clone();
    h.state_mut().execute("scene.setSheet", json!({"scene": twin, "objective": "Find the key"})).unwrap();
    h.state_mut().execute("annotation.create", json!({"anchor": {"kind": "scene", "scene": twin}, "text": "twin-note"})).unwrap();
    step(&mut h, 3);
    assert_eq!(objective_shown(&mut h), "", "the caret is on the first twin");

    // The author selects the fourth twin, then drags it to second place: old 3, new 1, first twin 0.
    let at = grab(row(&h, 3));
    click(&mut h, at);
    assert_eq!(objective_shown(&mut h), "Find the key");
    drag_to_gap(&mut h, 3, 1);
    assert_eq!(scene_ids(&h)[1], twin, "the twin is second now");
    assert_eq!(objective_shown(&mut h), "Find the key", "after the drop");
    h.state_mut().inspector_tab = scriptcraft_ui_egui::shell::INSPECTOR_NOTES;
    step(&mut h, 3);
    assert!(h.query_by_label("twin-note").is_some(), "and its note");

    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 2);
    assert_eq!(scene_ids(&h)[3], twin);
    assert_eq!(objective_shown(&mut h), "Find the key", "after undo");
    h.state_mut().execute("edit.redo", json!({})).unwrap();
    step(&mut h, 2);
    assert_eq!(scene_ids(&h)[1], twin);
    assert_eq!(objective_shown(&mut h), "Find the key", "after redo");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_act_row_does_not_drag() {
    let (mut h, dir) = acts_window("act-row");
    let outline = h.state().session.script.outline();
    let (ids, before) = (scene_ids(&h), depth(&h));
    h.state_mut().set_status("");
    // ACT II (position 3) is pulled to the top of the list, then into act I.
    for gap in [0, 2] {
        let from = grab(row(&h, 3));
        let to = pos2(from.x, gap_before(&h, gap));
        drag(&mut h, from, to);
        assert_eq!(h.state().session.script.outline(), outline, "the outline is as it was (gap {gap})");
        assert_eq!((scene_ids(&h), depth(&h)), (ids.clone(), before));
        assert!(matches!(h.state().status_message(), None | Some("")), "and nothing was said: {:?}", h.state().status_message());
    }
    // A scene dragged the same way does move: the gesture itself is sound.
    drag_to_gap(&mut h, 4, 2);
    assert_eq!(depth(&h), before + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What each follower shows as the current scene: the Navigator row, the ribbon cell, the Scene tab.
fn followers(h: &mut Window) -> (Option<usize>, Option<usize>, bool, usize) {
    let nav: Option<usize> = h.ctx.data(|d| d.get_temp::<Option<usize>>(Id::new("navigator-current"))).flatten();
    let ribbon = h.state().theatre_ui.hits.current;
    h.state_mut().inspector_tab = scriptcraft_ui_egui::shell::INSPECTOR_SCENE;
    step(h, 2);
    let tab = nav.is_some_and(|n| {
        let heading = &h.state().session.script.scenes()[n].heading;
        h.query_by_label(&format!("{}  {heading}", n + 1)).is_some()
    });
    let caret = h.state().session.script.scene_of(h.state().session.sel.focus.para).unwrap_or(usize::MAX);
    (nav, ribbon, tab, caret)
}

#[test]
fn the_navigator_the_ribbon_and_the_scene_tab_show_the_same_scene() {
    let dir = scratch("followers");
    let mut app = ScriptApp::new(Session::new(bal()));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = Language::English;
    app.prefs.layout.inspector_open = true;
    let mut h = harness(app);
    step(&mut h, 5);

    let at = grab(row(&h, 6));
    click(&mut h, at);
    assert_eq!(followers(&mut h), (Some(4), Some(4), true, 4), "a Navigator click on the fifth scene");

    let cell = h.state().theatre_ui.hits.ribbon.iter().find(|(i, _)| *i == 1).map(|(_, r)| r.center()).unwrap();
    click(&mut h, cell);
    assert_eq!(followers(&mut h), (Some(1), Some(1), true, 1), "a ribbon click on the second scene");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_ribbon_act_click_in_plan_selects_the_act_and_stays_in_plan() {
    let mut app = ScriptApp::new(Session::new(bal()));
    app.dialogs = false;
    app.canvas.blink = false;
    let mut h = harness(app);
    step(&mut h, 5);
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    step(&mut h, 3);
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan);
    // The band of act II sits just above its first cell, which is scene 3.
    let first = h.state().theatre_ui.hits.ribbon.iter().find(|(i, _)| *i == 3).map(|(_, r)| *r).unwrap();
    click(&mut h, pos2(first.center().x, first.top() - 9.0));
    assert_eq!(h.state().session.script.scene_of(h.state().session.sel.focus.para), Some(3), "the caret went to the act's heading");
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan);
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

/// A play shaped like a French Fountain manuscript: sections only, no INT./EXT. heading.
const SECTIONS_ONLY: &str = "Title: A Small Play\nAuthor: Someone\n\n# ACTE I.\n\nDarkness. The NARRATOR comes forward.\n\nNARRATOR\nGood evening.\n\n# ACTE II.\n\n## SCENE I.\n\nA salon. GERALD reads.\n\nGERALD\nWho is there?\n\n## SCENE II.\n\nThe garden at dusk.\n\nLUCIE\nIt is late.\n";

/// The text of the paragraph the caret is in.
fn caret_text(h: &Window) -> String {
    let s = &h.state().session;
    s.script.paras[s.sel.focus.para].text.clone()
}

#[test]
fn a_click_on_a_section_row_goes_to_that_section_in_a_play_without_scene_headings() {
    let dir = scratch("sections-only");
    let mut h = window_over(&dir, SECTIONS_ONLY, false);
    assert!(h.state().session.script.scenes().is_empty());
    assert_eq!(rows(&h).len(), 4, "two acts and two scenes are listed");
    let expected =
        [(0, "Darkness. The NARRATOR comes forward."), (1, "A salon. GERALD reads."), (2, "A salon. GERALD reads."), (3, "The garden at dusk.")];
    for (position, text) in expected {
        let at = grab(row(&h, position));
        click(&mut h, at);
        assert_eq!(caret_text(&h), text, "row {position} goes to its own text, not to the end");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_click_on_a_section_after_the_last_scene_heading_goes_to_that_section() {
    let dir = scratch("sections-screenplay");
    let script = "# ACT ONE\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\n### The call\n\nThe phone rings.\n\n# ACT TWO\n\nMarta runs out.\n\nThe door slams.\n";
    let mut h = window_over(&dir, script, false);
    // Outline: [ACT ONE, kitchen, The call, ACT TWO].
    assert_eq!(rows(&h).len(), 4);
    let expected = [(0, "INT. KITCHEN - NIGHT"), (2, "The phone rings."), (3, "Marta runs out.")];
    for (position, text) in expected {
        let at = grab(row(&h, position));
        click(&mut h, at);
        assert_eq!(caret_text(&h), text, "row {position} goes to its own text");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A play of three acts and eight scenes, for the screenshots.
fn bal() -> scriptcraft_doc::Script {
    use scriptcraft_doc::{Element, Para, Script, StructureKind, StructurePoint, TheatreStyle};
    let scenes = [
        ("SC\u{c8}NE 1 \u{2013} LE JARDIN", "La Comtesse s\u{2019}impatiente et accueille Armand.", ["LA COMTESSE", "ARMAND"]),
        ("SC\u{c8}NE 2 \u{2013} LE SALON", "Armand sort. Juliette apporte un plateau.", ["LA COMTESSE", "JULIETTE"]),
        ("SC\u{c8}NE 3 \u{2013} LA V\u{c9}RANDA", "", ["ARMAND", "JULIETTE"]),
        ("SC\u{c8}NE 1 \u{2013} LE JARDIN", "Trois ans plus tard. Les masques sont tomb\u{e9}s.", ["LA COMTESSE", "ARMAND"]),
        ("SC\u{c8}NE 2 \u{2013} LA CAVE", "Juliette d\u{e9}couvre la cave.", ["JULIETTE", "ARMAND"]),
        ("SC\u{c8}NE 3 \u{2013} LE GRENIER", "", ["LA COMTESSE", "JULIETTE"]),
        ("SC\u{c8}NE 1 \u{2013} LE SALON", "Le bal commence.", ["LA COMTESSE", "ARMAND"]),
        ("SC\u{c8}NE 2 \u{2013} LE JARDIN", "", ["ARMAND", "JULIETTE"]),
    ];
    let (mut paras, mut starts) = (Vec::new(), Vec::new());
    for (heading, summary, cast) in scenes {
        starts.push(paras.len());
        let mut head = Para::new(Element::SceneHeading, heading);
        head.summary = summary.to_string();
        paras.push(head);
        for who in cast {
            paras.push(Para::new(Element::Character, who));
            paras.push(Para::new(Element::Dialogue, "Madame, vous \u{ea}tes en avance sur vos regrets."));
        }
    }
    let mut script = Script::from_paras(paras).unwrap();
    for (at, title) in [(0, "ACTE I"), (3, "ACTE II"), (6, "ACTE III")] {
        script.paras[starts[at]].structure.push(StructurePoint::new(StructureKind::Act, title, "", None));
    }
    script.settings.set_theatre_style(TheatreStyle::Centered);
    script
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_navigator -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the Navigator"]
fn renders_the_navigator_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    for (width, height) in [(1440.0, 900.0), (1280.0, 720.0)] {
        for dark in [false, true] {
            let name =
                |what: &str| out.join(format!("navigator-{what}-{}-{}x{}.png", if dark { "sombre" } else { "clair" }, width as u32, height as u32));
            let window = || {
                let mut app = ScriptApp::new(Session::new(bal()));
                app.dialogs = false;
                app.canvas.blink = false;
                app.prefs.appearance.language = Language::French;
                app.prefs.layout.inspector_open = true;
                let mut h = harness_sized(app, egui::vec2(width, height));
                step(&mut h, 5);
                h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
                h.state_mut().execute("scene.goto", json!({"index": 1})).unwrap();
                step(&mut h, 4);
                h
            };
            let shot = |h: &mut Window, path: PathBuf| {
                h.state_mut().set_status("");
                step(h, 4);
                h.render().expect("render").save(path).expect("save");
            };

            // A search for a cue name narrows the tree to the scenes and acts that hold it.
            let mut h = window();
            h.get_by_label("Rechercher\u{2026}").click();
            step(&mut h, 2);
            push(&mut h, Event::Text("juliette".into()));
            step(&mut h, 4);
            shot(&mut h, name("recherche"));

            // A scene held between two acts: the line sits in act I, indented under it.
            let mut h = window();
            let from = grab(row(&h, 6));
            let to = pos2(from.x, gap_before(&h, 4));
            begin_drag(&mut h, from, to);
            shot(&mut h, name("glisser"));

            // Plan: the outline board and the ribbon show the scene the Navigator selected.
            let mut h = window();
            h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
            h.state_mut().execute("ui.view.outline", json!({})).unwrap();
            step(&mut h, 4);
            let at = grab(row(&h, 6));
            click(&mut h, at);
            shot(&mut h, name("plan"));
        }
    }
}

fn harness_sized(app: ScriptApp, size: egui::Vec2) -> Window {
    egui_kittest::Harness::builder().with_size(size).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}
