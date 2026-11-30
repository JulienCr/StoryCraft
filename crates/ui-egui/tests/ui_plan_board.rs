//! The Plan board (SC-016c): cards under their act header, the selection mirrored from the Navigator, a grip
//! to drag a card, one undo step per summary edit, and the scene status. Drags and clicks are real pointer
//! events through the headless window; the board publishes the rectangles it drew in egui temp data.

use std::path::{Path, PathBuf};

use egui::{Event, Id, PointerButton, Pos2, Rect, pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::{INSPECTOR_NOTES, INSPECTOR_SCENE, Mode};
use scriptcraft_ui_egui::{ScriptApp, View};
use serde_json::json;
use storycraft_bible::{Bible, Character};

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nMARTA\nIt is late.\n\nINT. GARDEN - DAY\n\nBirds sing.\n\nEXT. STREET - DAY\n\nRain falls.\n\nJULIETTE\nWho goes there?\n\nINT. CELLAR - NIGHT\n\nA cold draught.\n";
const STALE: &str = "The scene is no longer where you picked it up: nothing was moved.";

/// Five scenes with the same heading and the same content: only their ids tell them apart.
const TWINS: &str = "INT. GARDEN - DAY\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.\n\nINT. GARDEN - DAY\n\nBirds.\n";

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

fn step(h: &mut Window, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-plan-board-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(dir: &Path, inspector_width: f64) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = Language::English;
    app.prefs.layout.inspector_open = true;
    app.prefs.layout.inspector_width = inspector_width;
    app
}

/// A window on `script` from a plain file, in Plan mode; with two acts when `acts`. Outline positions:
/// `[ACT I, kitchen, garden, ACT II, street, cellar]` = 0..=5.
fn plan_over(dir: &Path, script: &str, acts: bool) -> Window {
    plan_with_inspector(dir, script, acts, 290.0)
}

fn plan_with_inspector(dir: &Path, script: &str, acts: bool, inspector_width: f64) -> Window {
    let file = dir.join("play.fountain");
    std::fs::write(&file, script).unwrap();
    let mut h = harness_sized(app_in(dir, inspector_width), egui::vec2(1280.0, 1000.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    if acts {
        h.state_mut().execute("structure.add", json!({"kind": "act", "title": "ACT I", "before": 0})).unwrap();
        h.state_mut().execute("structure.add", json!({"kind": "act", "title": "ACT II", "before": 2})).unwrap();
    }
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    step(&mut h, 4);
    h
}

fn acts_plan(name: &str) -> (Window, PathBuf) {
    let dir = scratch(name);
    (plan_over(&dir, SCRIPT, true), dir)
}

/// A project over `script`, in Plan mode; returns its root too.
fn project_plan(dir: &Path, script: &str, acts: bool) -> (Window, PathBuf) {
    project_plan_with_inspector(dir, script, acts, 290.0)
}

fn project_plan_with_inspector(dir: &Path, script: &str, acts: bool, inspector_width: f64) -> (Window, PathBuf) {
    let mut h = plan_with_inspector(dir, script, acts, inspector_width);
    let root = dir.join("Play.storycraft");
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    (h, root)
}

/// The cards of the last frame: (scene index, outline position, rectangle), in the order drawn.
fn cards(h: &Window) -> Vec<(usize, usize, Rect)> {
    h.ctx.data(|d| d.get_temp(Id::new("board-cards"))).unwrap_or_default()
}

fn card(h: &Window, scene: usize) -> Rect {
    cards(h).into_iter().find(|(s, _, _)| *s == scene).map(|(_, _, r)| r).unwrap_or_else(|| panic!("no card for scene {scene}"))
}

fn shown_scenes(h: &Window) -> Vec<usize> {
    cards(h).iter().map(|(s, _, _)| *s).collect()
}

fn grip(h: &Window, scene: usize) -> Rect {
    let grips: Vec<(usize, Rect)> = h.ctx.data(|d| d.get_temp(Id::new("board-grips"))).unwrap_or_default();
    grips.into_iter().find(|(s, _)| *s == scene).map(|(_, r)| r).unwrap_or_else(|| panic!("no grip for scene {scene}"))
}

/// The act and sequence headers: (outline position, rectangle).
fn headers(h: &Window) -> Vec<(usize, Rect)> {
    h.ctx.data(|d| d.get_temp(Id::new("board-headers"))).unwrap_or_default()
}

fn header(h: &Window, position: usize) -> Rect {
    headers(h).into_iter().find(|(p, _)| *p == position).map(|(_, r)| r).unwrap_or_else(|| panic!("no header at outline position {position}"))
}

fn board_current(h: &Window) -> Option<usize> {
    h.ctx.data(|d| d.get_temp::<Option<usize>>(Id::new("board-current"))).flatten()
}

fn navigator_current(h: &Window) -> Option<usize> {
    h.ctx.data(|d| d.get_temp::<Option<usize>>(Id::new("navigator-current"))).flatten()
}

fn navigator_row(h: &Window, position: usize) -> Rect {
    let rows: Vec<(usize, Rect)> = h.ctx.data(|d| d.get_temp(Id::new("navigator-rows"))).unwrap_or_default();
    rows.into_iter().find(|(p, _)| *p == position).map(|(_, r)| r).unwrap_or_else(|| panic!("no Navigator row at {position}"))
}

fn scene_ids(h: &Window) -> Vec<String> {
    let s = &h.state().session;
    s.script.scenes().iter().map(|sc| s.scene_id_of(sc.para).unwrap().to_string()).collect()
}

fn headings(h: &Window) -> Vec<String> {
    h.state().session.script.scenes().iter().map(|s| s.heading.clone()).collect()
}

fn act_of(h: &Window, scene: usize) -> Option<String> {
    let s = &h.state().session.script;
    s.paras[s.scenes()[scene].para].structure.last().map(|p| p.title.clone())
}

fn depth(h: &Window) -> usize {
    h.state().session.undo_depth()
}

fn caret_scene(h: &Window) -> Option<usize> {
    let s = &h.state().session;
    s.script.scene_of(s.sel.focus.para)
}

fn push(h: &mut Window, e: Event) {
    h.state_mut().synthetic.push(e);
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
}

fn begin_drag(h: &mut Window, from: Pos2, to: Pos2) {
    push(h, Event::PointerMoved(from));
    step(h, 1);
    push(h, button(from, true));
    step(h, 1);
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

/// Two presses in one frame: egui counts them as a double click.
fn double_click(h: &mut Window, at: Pos2) {
    push(h, Event::PointerMoved(at));
    step(h, 1);
    for pressed in [true, false, true, false] {
        push(h, button(at, pressed));
    }
    step(h, 3);
}

fn escape() -> Event {
    Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

/// A spot of a card that is neither its grip, its summary nor its button: the heading line.
fn blank_of(r: Rect) -> Pos2 {
    pos2(r.center().x, r.top() + 24.0)
}

/// A spot in the summary editor of a card.
fn summary_of(r: Rect) -> Pos2 {
    pos2(r.left() + 40.0, r.top() + 90.0)
}

/// The pointer spot that drops before card `scene`: the left half of its card.
fn before_card(h: &Window, scene: usize) -> Pos2 {
    let r = card(h, scene);
    pos2(r.left() + 20.0, r.center().y)
}

/// The pointer spot that drops after card `scene`: the right half of its card.
fn after_card(h: &Window, scene: usize) -> Pos2 {
    let r = card(h, scene);
    pos2(r.right() - 20.0, r.center().y)
}

fn drag_grip_to(h: &mut Window, scene: usize, to: Pos2) {
    let from = grip(h, scene).center();
    drag(h, from, to);
}

#[test]
fn the_selected_scene_has_a_card_outline_and_follows_the_navigator() {
    let (mut h, dir) = acts_plan("selection");
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan);
    assert_eq!(board_current(&h), Some(0), "the caret is in the first scene");

    // A Navigator row selects the street (outline position 4, scene 2): the board shows the same one.
    let at = navigator_row(&h, 4).center();
    click(&mut h, pos2(at.x, at.y));
    assert_eq!((navigator_current(&h), board_current(&h)), (Some(2), Some(2)));
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan, "the Navigator leaves the window in Plan");

    // A card selects too, and the Navigator follows; one click does not open the page.
    {
        let at = blank_of(card(&h, 3));
        click(&mut h, at);
    }
    assert_eq!((caret_scene(&h), navigator_current(&h), board_current(&h)), (Some(3), Some(3), Some(3)));
    assert_ne!(h.state().view, View::Page);

    // A double click opens the page on that scene.
    let at = blank_of(card(&h, 1));
    double_click(&mut h, at);
    assert_eq!(caret_scene(&h), Some(1));
    assert_eq!(h.state().view, View::Page, "a double click opens the page");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cards_are_grouped_under_their_act_header() {
    let (h, dir) = acts_plan("groups");
    assert_eq!(headers(&h).iter().map(|(p, _)| *p).collect::<Vec<_>>(), [0, 3], "one header per act");
    assert_eq!(shown_scenes(&h), [0, 1, 2, 3], "every scene, in order");
    let (act1, act2) = (header(&h, 0), header(&h, 3));
    for scene in [0, 1] {
        let r = card(&h, scene);
        assert!(act1.bottom() <= r.top() && r.bottom() <= act2.top(), "scene {scene} sits between the two headers");
    }
    for scene in [2, 3] {
        assert!(act2.bottom() <= card(&h, scene).top(), "scene {scene} sits under ACT II");
    }
    assert!(card(&h, 1).left() > card(&h, 0).left() && (card(&h, 1).top() - card(&h, 0).top()).abs() < 1.0, "a row is filled before the next starts");
    let _ = std::fs::remove_dir_all(&dir);
}

const SECTIONS_PLAY: &str =
    "# ACTE I.\n\n## SCÈNE I.\n\nARNOLPHE\nEh bien, nous voici.\n\n## SCÈNE II.\n\nAGNÈS\nMe voici.\n\n# ACTE II.\n\n## SCÈNE I.\n\nUn salon.\n";

#[test]
fn a_play_marked_with_sections_shows_its_headers_and_an_empty_state_until_the_scenes_are_made() {
    let dir = scratch("sections-only");
    let mut h = plan_over(&dir, SECTIONS_PLAY, false);
    h.state_mut().execute("ui.toggleNavigator", json!({})).unwrap();
    h.state_mut().execute("ui.toggleInspector", json!({})).unwrap();
    step(&mut h, 3);
    assert!(shown_scenes(&h).is_empty(), "no scene heading, no card");
    assert_eq!(headers(&h).iter().map(|(p, _)| *p).collect::<Vec<_>>(), [0, 1, 2, 3, 4], "every act and section is still drawn");
    assert!(h.query_by_label_contains("No scene: scenes start at a scene heading.").is_some());

    h.get_by_label("Turn the ## sections into scenes").click();
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [0, 1, 2], "the sections are now cards");
    assert_eq!(headers(&h).iter().map(|(p, _)| *p).collect::<Vec<_>>(), [0, 3], "the acts stay, the sections are gone");
    assert_eq!(act_of(&h, 2).as_deref(), Some("ACTE II."));
    assert!(h.query_by_label("Turn the ## sections into scenes").is_none());

    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 3);
    assert!(shown_scenes(&h).is_empty() && h.query_by_label("Turn the ## sections into scenes").is_some(), "undo gives the empty board back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_board_with_acts_and_no_sections_has_the_empty_state_but_no_button() {
    let dir = scratch("acts-only");
    let mut h = plan_over(&dir, "# ACTE I.\n\nUn salon.\n", false);
    h.state_mut().execute("ui.toggleNavigator", json!({})).unwrap();
    h.state_mut().execute("ui.toggleInspector", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(headers(&h).iter().map(|(p, _)| *p).collect::<Vec<_>>(), [0]);
    assert!(h.query_by_label_contains("No scene: scenes start at a scene heading.").is_some());
    assert!(h.query_by_label("Turn the ## sections into scenes").is_none(), "there is no section to turn");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dropping_a_card_on_an_act_header_puts_it_first_in_the_act() {
    let (mut h, dir) = acts_plan("header-drop");
    let (ids, before) = (scene_ids(&h), depth(&h));
    assert_eq!((act_of(&h, 1).as_deref(), act_of(&h, 2).as_deref()), (None, Some("ACT II")), "the garden closes act I");

    let on_header = header(&h, 3).center();
    drag_grip_to(&mut h, 1, on_header);
    assert_eq!(scene_ids(&h), ids, "the order of the scenes did not change: only the act they open did");
    assert_eq!(act_of(&h, 1).as_deref(), Some("ACT II"), "the garden now opens act II");
    assert_eq!(depth(&h), before + 1, "one drop is one undo step");
    assert_eq!(caret_scene(&h), Some(1), "the caret follows the moved scene");
    assert!(card(&h, 1).top() > header(&h, 2).bottom(), "and its card is drawn under that header, now at outline position 2");

    // Dropped on the header of the act it already opens: nothing to do.
    let (after, steps) = (scene_ids(&h), depth(&h));
    {
        let to = header(&h, 2).center();
        drag_grip_to(&mut h, 1, to);
    }
    assert_eq!((scene_ids(&h), depth(&h)), (after, steps), "already first in the act: no step");

    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(act_of(&h, 1), None, "one undo puts it back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dropping_between_cards_moves_the_scene_there_with_one_guarded_step() {
    let (mut h, dir) = acts_plan("between");
    let (ids, before) = (scene_ids(&h), depth(&h));

    // The cellar goes before the garden: the left half of the garden's card.
    {
        let to = before_card(&h, 1);
        drag_grip_to(&mut h, 3, to);
    }
    assert_eq!(headings(&h), ["INT. KITCHEN - NIGHT", "INT. CELLAR - NIGHT", "INT. GARDEN - DAY", "EXT. STREET - DAY"]);
    assert_eq!(scene_ids(&h), [ids[0].clone(), ids[3].clone(), ids[1].clone(), ids[2].clone()], "ids travel with their scenes");
    assert_eq!(depth(&h), before + 1);
    assert_eq!(act_of(&h, 1), None, "it joined act I");

    // Back to the end, after the street: the right half of the last card.
    {
        let to = after_card(&h, 3);
        drag_grip_to(&mut h, 1, to);
    }
    assert_eq!(scene_ids(&h), [ids[0].clone(), ids[1].clone(), ids[2].clone(), ids[3].clone()]);
    assert_eq!(act_of(&h, 2).as_deref(), Some("ACT II"), "the street opens act II again");

    // Left where it is, on its own card: no step.
    let (now, steps) = (scene_ids(&h), depth(&h));
    {
        let to = card(&h, 2).center() + egui::vec2(-90.0, 30.0);
        drag_grip_to(&mut h, 2, to);
    }
    assert_eq!((scene_ids(&h), depth(&h)), (now, steps), "a drop on its own place is no move");

    // A scene the control channel moved while the card was held is not dropped on a stale place.
    let from = grip(&h, 3).center();
    let target = after_card(&h, 0);
    begin_drag(&mut h, from, target);
    h.state_mut().execute("scene.move", json!({"from": 0, "to": 3})).unwrap();
    step(&mut h, 2);
    let (order, steps) = (scene_ids(&h), depth(&h));
    let target = after_card(&h, 0);
    end_drag(&mut h, target);
    assert_eq!((scene_ids(&h), depth(&h)), (order, steps), "the guard refused it");
    assert_eq!(h.state().status_message(), Some(STALE));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn escape_and_a_drop_outside_the_board_cancel_the_drag_and_a_card_body_does_not_drag() {
    let (mut h, dir) = acts_plan("cancel");
    let (ids, before) = (scene_ids(&h), depth(&h));
    let from = grip(&h, 3).center();
    let target = before_card(&h, 1);

    begin_drag(&mut h, from, target);
    push(&mut h, escape());
    step(&mut h, 1);
    end_drag(&mut h, target);
    assert_eq!((scene_ids(&h), depth(&h)), (ids.clone(), before), "Esc cancels");

    begin_drag(&mut h, from, target);
    end_drag(&mut h, pos2(20.0, 700.0));
    assert_eq!((scene_ids(&h), depth(&h)), (ids.clone(), before), "a drop away from the board cancels");
    assert_eq!(h.state().status_message(), None);

    // The body of a card is not a handle: the summary field keeps its own gestures.
    let body = blank_of(card(&h, 3));
    {
        let to = before_card(&h, 1);
        drag(&mut h, body, to);
    }
    assert_eq!((scene_ids(&h), depth(&h)), (ids, before), "only the grip drags");

    drag_grip_to(&mut h, 3, target);
    assert_eq!(depth(&h), before + 1, "the same gesture from the grip moves the scene");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn typing_in_a_card_summary_is_one_undo_step() {
    let (mut h, dir) = acts_plan("summary");
    let before = depth(&h);
    {
        let at = summary_of(card(&h, 1));
        click(&mut h, at);
    }
    for word in ["Bi", "rds", " sing"] {
        push(&mut h, Event::Text(word.into()));
        step(&mut h, 2);
    }
    // Leaving the field writes the draft once.
    {
        let at = blank_of(card(&h, 3));
        click(&mut h, at);
    }
    assert_eq!(h.state().session.script.scenes()[1].summary, "Birds sing");
    assert_eq!(depth(&h), before + 1, "three keystrokes, one step");

    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes()[1].summary, "", "one undo takes the whole edit away");
    h.state_mut().execute("edit.redo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes()[1].summary, "Birds sing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_summary_typed_in_a_card_is_kept_by_the_card_whose_scene_moved() {
    let dir = scratch("summary-twins");
    let mut h = plan_over(&dir, TWINS, false);
    let ids = scene_ids(&h);
    {
        let at = summary_of(card(&h, 3));
        click(&mut h, at);
    }
    push(&mut h, Event::Text("Fourth".into()));
    step(&mut h, 3);

    // The drag starts from the grip of another card while the draft is still pending.
    {
        let to = before_card(&h, 1);
        drag_grip_to(&mut h, 4, to);
    }
    assert_eq!(scene_ids(&h)[1], ids[4], "the last twin moved to second place");
    let scenes = h.state().session.script.scenes();
    let at_fourth = scene_ids(&h).iter().position(|id| *id == ids[3]).unwrap();
    assert_eq!(scenes[at_fourth].summary, "Fourth", "the draft landed on the scene it was typed in");
    assert_eq!(scenes.iter().filter(|s| !s.summary.is_empty()).count(), 1, "and on no other twin");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The combo box that shows `text`: egui keeps its choice as the value of the node, not as its label.
fn combo<'a>(h: &'a Window, text: &str) -> egui_kittest::Node<'a> {
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(text))
        .unwrap_or_else(|| panic!("no combo box shows {text:?}"))
}

/// What the Inspector's status field shows when no status is set.
const NO_STATUS: &str = "No status";

fn inspector_scene_tab(h: &mut Window) {
    h.state_mut().inspector_tab = INSPECTOR_SCENE;
    step(h, 3);
}

/// Choose `label` in the Inspector's status field.
fn set_status_in_inspector(h: &mut Window, current: &str, label: &str) {
    inspector_scene_tab(h);
    combo(h, current).click();
    step(h, 3);
    h.get_by_label(label).click();
    step(h, 3);
}

/// The scenes whose card shows the status chip `label` (matched by position, so twins tell on identity alone).
fn cards_showing(h: &Window, label: &str) -> Vec<usize> {
    let chips: Vec<Rect> = h.query_all_by_label(label).map(|n| n.rect()).collect();
    let mut found: Vec<usize> = cards(h).into_iter().filter(|(_, _, r)| chips.iter().any(|c| r.contains(c.center()))).map(|(s, _, _)| s).collect();
    found.sort_unstable();
    found
}

#[test]
fn a_status_set_in_the_inspector_shows_on_the_card_and_survives_save_reopen_and_a_move() {
    let dir = scratch("status");
    let (mut h, root) = project_plan(&dir, TWINS, false);
    let ids = scene_ids(&h);
    assert!(cards_showing(&h, "Status: Written").is_empty());

    {
        let at = blank_of(card(&h, 3));
        click(&mut h, at);
    }
    set_status_in_inspector(&mut h, NO_STATUS, "Written");
    assert_eq!(cards_showing(&h, "Status: Written"), [3], "the chip is on the fourth twin only");

    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("project.close", json!({})).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    step(&mut h, 4);
    assert_eq!(scene_ids(&h), ids, "the scenes kept their ids");
    assert_eq!(cards_showing(&h, "Status: Written"), [3], "after reopening");

    // The fourth twin goes to second place: its status goes with it, not the card at the old place.
    let steps = depth(&h);
    {
        let to = before_card(&h, 1);
        drag_grip_to(&mut h, 3, to);
    }
    assert_eq!(scene_ids(&h)[1], ids[3]);
    assert_eq!(depth(&h), steps + 1);
    assert_eq!(cards_showing(&h, "Status: Written"), [1], "after the move");

    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(cards_showing(&h, "Status: Written"), [3], "undo puts the status back with its scene");
    h.state_mut().execute("edit.redo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(cards_showing(&h, "Status: Written"), [1], "and redo moves it again");

    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("project.close", json!({})).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 4);
    assert_eq!(cards_showing(&h, "Status: Written"), [1], "after the move, a save and a reopen");

    // Cleared in the Inspector, the chip goes.
    {
        let at = blank_of(card(&h, 1));
        click(&mut h, at);
    }
    set_status_in_inspector(&mut h, "Written", NO_STATUS);
    assert!(cards_showing(&h, "Status: Written").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_status_the_board_offers_is_one_the_engine_accepts() {
    let dir = scratch("status-values");
    let (mut h, _) = project_plan(&dir, SCRIPT, false);
    let scene = scene_ids(&h)[0].clone();
    for (id, label) in [("idea", "Idea"), ("in_progress", "In progress"), ("written", "Written"), ("to_rewrite", "To rewrite")] {
        h.state_mut().execute("scene.setSheet", json!({"scene": scene, "status": id})).unwrap();
        step(&mut h, 3);
        assert_eq!(cards_showing(&h, &format!("Status: {label}")), [0], "{id}");
    }
    // A status a later version wrote is shown as it is, not hidden.
    let row = json!({"status": "archived"});
    h.state_mut()
        .execute(
            "project.applyPatches",
            json!({"patches": [{"table": "scene_sheet", "id": scene, "expect": {"status": "to_rewrite"}, "value": row}]}),
        )
        .unwrap();
    step(&mut h, 3);
    assert_eq!(cards_showing(&h, "Status: archived"), [0]);
    // One that is not even text is shown as it is written, and the Inspector still reads the row.
    h.state_mut().execute("project.applyPatches", json!({"patches": [{"table": "scene_sheet", "id": scene, "expect": {"status": "archived"}, "value": {"status": 3, "objective": "Still here"}}]})).unwrap();
    step(&mut h, 3);
    assert_eq!(cards_showing(&h, "Status: 3"), [0]);
    assert_eq!(h.state().session.scene_sheets().unwrap().unwrap().get(&scene).map(|sh| sh.objective.clone()).as_deref(), Some("Still here"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_status_filter_hides_other_cards_and_disables_drag() {
    let dir = scratch("status-filter");
    let (mut h, _) = project_plan(&dir, SCRIPT, true);
    for (scene, status) in [(0, "written"), (1, "idea"), (2, "written")] {
        let id = scene_ids(&h)[scene].clone();
        h.state_mut().execute("scene.setSheet", json!({"scene": id, "status": status})).unwrap();
    }
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [0, 1, 2, 3]);

    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 2);
    combo(&h, "All statuses").click();
    step(&mut h, 3);
    h.get_by_label("Written").click();
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [0, 2], "only the written scenes are left");
    assert_eq!(headers(&h).iter().map(|(p, _)| *p).collect::<Vec<_>>(), [0, 3], "each keeps its act");

    let (ids, before) = (scene_ids(&h), depth(&h));
    {
        let to = before_card(&h, 0);
        drag_grip_to(&mut h, 2, to);
    }
    assert_eq!((scene_ids(&h), depth(&h)), (ids, before), "a filtered board does not rearrange");

    // The filter off, the same gesture moves the scene.
    combo(&h, "Written").click();
    step(&mut h, 3);
    h.get_by_label("All statuses").click();
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [0, 1, 2, 3]);
    {
        let to = before_card(&h, 0);
        drag_grip_to(&mut h, 2, to);
    }
    assert_eq!(depth(&h), before + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn leaving_a_project_for_a_plain_file_hides_the_status_chip_and_filter() {
    let dir = scratch("to-plain");
    let (mut h, _) = project_plan(&dir, SCRIPT, true);
    let id = scene_ids(&h)[0].clone();
    h.state_mut().execute("scene.setSheet", json!({"scene": id, "status": "written"})).unwrap();
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 3);
    assert_eq!(cards_showing(&h, "Status: Written"), [0], "the chip is there with a project");
    combo(&h, "All statuses").click();
    step(&mut h, 3);
    h.get_by_label("Written").click();
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [0], "and so is the filter, and it is on");

    h.state_mut().execute("project.close", json!({})).unwrap();
    let plain = dir.join("plain.fountain");
    std::fs::write(&plain, SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": plain.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    step(&mut h, 4);
    assert!(h.state().session.project_root().is_none());
    assert!(h.query_all_by_label_contains("Status: ").next().is_none(), "no chip");
    let combos: Vec<String> =
        h.query_all_by_role(egui::accesskit::Role::ComboBox).filter_map(|n| n.accesskit_node().value().map(|v| v.to_string())).collect();
    assert!(combos.iter().all(|c| c != "All statuses" && c != "Written"), "no status filter, and the old choice is gone: {combos:?}");
    assert_eq!(shown_scenes(&h).len(), 4, "every scene is drawn again");
    assert_eq!(h.state().board_filter.status, None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_text_and_colour_filters_narrow_the_board_and_say_so_when_nothing_is_left() {
    let (mut h, dir) = acts_plan("filters");
    h.state_mut().execute("scene.setColor", json!({"index": 1, "color": "red"})).unwrap();
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 3);

    h.get_by_label("Filter…").click();
    step(&mut h, 2);
    push(&mut h, Event::Text("juliette".into()));
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [2], "a cue name that is not in the heading");
    assert_eq!(headers(&h).iter().map(|(p, _)| *p).collect::<Vec<_>>(), [3], "an act with no card left is not drawn");
    push(&mut h, Event::Text(" zzz".into()));
    step(&mut h, 3);
    assert!(shown_scenes(&h).is_empty());
    assert!(h.query_by_label_contains("No scene matches").is_some());

    h.get_by_label("Filter…").click();
    push(&mut h, escape());
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [0, 1, 2, 3], "Esc empties the filter");
    combo(&h, "All colours").click();
    step(&mut h, 3);
    h.get_by_label("red").click();
    step(&mut h, 3);
    assert_eq!(shown_scenes(&h), [1]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_project_the_status_chip_and_filter_are_hidden() {
    let (mut h, dir) = acts_plan("no-project");
    assert!(h.state().session.project_root().is_none());
    let shown =
        |h: &Window, text: &str| h.query_all_by_role(egui::accesskit::Role::ComboBox).any(|n| n.accesskit_node().value().as_deref() == Some(text));
    assert!(!shown(&h, "All statuses"), "no status filter");
    assert!(shown(&h, "All colours"), "the colour filter stays");
    assert!(h.query_all_by_label_contains("Status: ").next().is_none(), "no chip");
    inspector_scene_tab(&mut h);
    assert!(h.query_by_label(NO_STATUS).is_none(), "and no status field in the Inspector");
    let to = before_card(&h, 1);
    drag_grip_to(&mut h, 3, to);
    assert_eq!(headings(&h)[1], "INT. CELLAR - NIGHT", "the board still drags");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The chips drawn by the Inspector for the cue names of the first scene, narrow enough that the row is full.
fn narrow_inspector(dir: &Path) -> Window {
    let script = "INT. SALON - JOUR\n\nLE DUC\nBonjour.\n\nLA COMTESSE\nBonsoir.\n\nARMAND DE LA TOUR\nSalut.\n\nMADAME DE ROCHEFORT\nEnfin.\n";
    let app = app_in(dir, 180.0);
    let file = dir.join("salon.fountain");
    std::fs::write(&file, script).unwrap();
    let mut h = harness_sized(app, egui::vec2(1280.0, 1000.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().inspector_tab = INSPECTOR_SCENE;
    step(&mut h, 4);
    h
}

fn one_line(h: &Window, label: &str, max_height: f32) {
    let node = h.get_by_label(label);
    let r = node.rect();
    assert!(r.height() <= max_height, "{label} wrapped inside its chip: {r:?}");
}

#[test]
fn a_chip_stays_whole_when_the_row_is_full() {
    let dir = scratch("chips");
    let h = narrow_inspector(&dir);
    for name in ["LE DUC", "LA COMTESSE", "ARMAND DE LA TOUR", "MADAME DE ROCHEFORT"] {
        one_line(&h, name, 20.0);
    }

    // The same names as bible characters: buttons that open their sheet.
    let script = "INT. SALON - JOUR\n\nLE DUC\nBonjour.\n\nLA COMTESSE\nBonsoir.\n\nARMAND DE LA TOUR\nSalut.\n\nMADAME DE ROCHEFORT\nEnfin.\n\nLE GRAND CHAMBELLAN DE FRANCE\nSire.\n";
    let (mut h, _) = project_plan_with_inspector(&scratch("chips-bible"), script, false, 180.0);
    let names = [("c-duc", "Le Duc"), ("c-com", "La Comtesse"), ("c-arm", "Armand de la Tour"), ("c-mad", "Madame de Rochefort")];
    for (id, name) in names {
        let bible: Bible = h.state().session.bible().unwrap().unwrap();
        let patches = bible.create_character(Character::new(id, name)).unwrap();
        h.state_mut().execute("bible.apply", json!({"patches": patches})).unwrap();
    }
    h.state_mut().execute("ui.mode", json!({"mode": "writing"})).unwrap();
    inspector_scene_tab(&mut h);
    step(&mut h, 4);
    for (_, name) in names {
        one_line(&h, &format!("Open the sheet of {name}"), 30.0);
    }
    // A speaker the bible has no sheet for is plain text, which must not wrap inside its name either.
    one_line(&h, "LE GRAND CHAMBELLAN DE FRANCE", 20.0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A play of three acts for the screenshots.
fn bal() -> scriptcraft_doc::Script {
    use scriptcraft_doc::{Element, Para, Script, StructureKind, StructurePoint, TheatreStyle};
    let scenes = [
        ("SC\u{c8}NE 1 \u{2013} LE JARDIN", "La Comtesse s\u{2019}impatiente et accueille Armand.", ["LA COMTESSE", "ARMAND"]),
        ("SC\u{c8}NE 2 \u{2013} LE SALON", "Armand sort. Juliette apporte un plateau.", ["LA COMTESSE", "JULIETTE"]),
        ("SC\u{c8}NE 3 \u{2013} LA V\u{c9}RANDA", "Trois ans plus tard. Les masques sont tomb\u{e9}s.", ["ARMAND", "JULIETTE"]),
        ("SC\u{c8}NE 4 \u{2013} LA CAVE", "Juliette d\u{e9}couvre la cave.", ["JULIETTE", "ARMAND"]),
        ("SC\u{c8}NE 5 \u{2013} LE GRENIER", "", ["LA COMTESSE", "JULIETTE"]),
        ("SC\u{c8}NE 6 \u{2013} LE SALON", "Le bal commence.", ["LA COMTESSE", "ARMAND"]),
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
    for (at, title) in [(0, "ACTE I"), (3, "ACTE II"), (5, "ACTE III")] {
        script.paras[starts[at]].structure.push(StructurePoint::new(StructureKind::Act, title, "", None));
    }
    script.settings.set_theatre_style(TheatreStyle::Centered);
    script
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_plan_board -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the Plan board"]
fn renders_the_plan_board_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    for (width, height) in [(1440.0, 900.0), (1280.0, 720.0)] {
        for dark in [false, true] {
            let name = |what: &str| out.join(format!("plan-{what}-{}-{}x{}.png", if dark { "sombre" } else { "clair" }, width as u32, height as u32));
            let windows = std::cell::Cell::new(0);
            let window = || {
                windows.set(windows.get() + 1);
                let dir = scratch(&format!("shots-{width}-{dark}-{}", windows.get()));
                let mut app = ScriptApp::new(Session::new(bal())).with_state_dir(dir.join("state"));
                app.dialogs = false;
                app.canvas.blink = false;
                app.prefs.appearance.language = Language::French;
                app.prefs.layout.inspector_open = true;
                let mut h = harness_sized(app, egui::vec2(width, height));
                step(&mut h, 5);
                let root = dir.join("Bal.storycraft");
                h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
                h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
                let statuses = ["written", "in_progress", "to_rewrite", "idea"];
                for (i, status) in statuses.iter().enumerate() {
                    let id = scene_ids(&h)[i].clone();
                    h.state_mut().execute("scene.setSheet", json!({"scene": id, "status": status})).unwrap();
                }
                let second = scene_ids(&h)[1].clone();
                h.state_mut().execute("scene.setSheet", json!({"scene": second, "objective": "Faire entrer le quotidien."})).unwrap();
                h.state_mut().execute("scene.setColor", json!({"index": 0, "color": "green"})).unwrap();
                h.state_mut().execute("scene.setColor", json!({"index": 1, "color": "blue"})).unwrap();
                h.state_mut().execute("scene.setColor", json!({"index": 2, "color": "orange"})).unwrap();
                h.state_mut().execute("scene.goto", json!({"index": 1})).unwrap();
                h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
                h.state_mut().inspector_tab = INSPECTOR_SCENE;
                step(&mut h, 5);
                h
            };
            let shot = |h: &mut Window, path: PathBuf| {
                h.state_mut().set_status("");
                step(h, 4);
                h.render().expect("render").save(path).expect("save");
            };

            let mut h = window();
            shot(&mut h, name("cartes"));

            // The Scene tab of the Inspector with its status field, the choices open.
            let mut h = window();
            h.state_mut().execute("ui.mode", json!({"mode": "writing"})).unwrap();
            step(&mut h, 3);
            combo(&h, "En cours").click();
            step(&mut h, 3);
            shot(&mut h, name("inspecteur"));

            // A card held over the gap before the second scene.
            let mut h = window();
            let from = grip(&h, 2).center();
            let to = before_card(&h, 1);
            begin_drag(&mut h, from, to);
            shot(&mut h, name("glisser"));
        }
    }
}

#[test]
fn a_drop_in_the_second_of_two_boards_moves_the_scene() {
    let (mut h, dir) = acts_plan("two-panes");
    h.state_mut().execute("ui.split", json!({"mode": "side"})).unwrap();
    h.state_mut().execute("ui.splitView", json!({"pane": 1, "view": "cards"})).unwrap();
    step(&mut h, 4);
    let (ids, before) = (scene_ids(&h), depth(&h));
    let to = before_card(&h, 1);
    drag_grip_to(&mut h, 3, to);
    assert_ne!(scene_ids(&h), ids, "the drop in the second board moved the scene");
    assert_eq!(depth(&h), before + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_selection_made_elsewhere_is_revealed_by_both_boards() {
    let script: String = (0..40).map(|n| format!("INT. ROOM {n} - DAY\n\nSomething happens.\n\n")).collect();
    let dir = scratch("two-panes-reveal");
    let mut h = plan_over(&dir, &script, false);
    h.state_mut().execute("ui.split", json!({"mode": "side"})).unwrap();
    h.state_mut().execute("ui.splitView", json!({"pane": 1, "view": "cards"})).unwrap();
    step(&mut h, 4);
    h.state_mut().execute("scene.goto", json!({"index": 39})).unwrap();
    step(&mut h, 6);
    let visible = h.ctx.content_rect();
    assert!(visible.contains_rect(card(&h, 39)), "the second board scrolled to the selected card");
    let _ = std::fs::remove_dir_all(&dir);
}
