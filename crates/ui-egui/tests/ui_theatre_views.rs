//! The theatre views of SC-012c in the window: the ribbon of acts and scenes, the cast column and
//! « Qui est en scène ? », shown in a play only, each hidden on its own.

use std::path::{Path, PathBuf};

use egui::{Event, PointerButton, Pos2, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_doc::{Element, Para, Script, StructureKind, StructurePoint, TheatreStyle};
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::{ScriptApp, View, theatre_ui};
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

/// Two acts, four scenes, three roles: LA COMTESSE speaks 3 times, ARMAND 3, JULIETTE 2.
fn play_script() -> Script {
    use Element::{Character as C, Dialogue as D, SceneHeading as H};
    let rows = [
        (H, "SC\u{c8}NE 1"),
        (C, "LA COMTESSE"),
        (D, "Quelle chaleur."),
        (C, "ARMAND"),
        (D, "Madame."),
        (C, "LA COMTESSE (V.O.)"),
        (D, "Encore."),
        (H, "SC\u{c8}NE 2"),
        (C, "JULIETTE"),
        (D, "Un plateau."),
        (C, "ARMAND"),
        (D, "Merci."),
        (H, "SC\u{c8}NE 1"),
        (C, "LA COMTESSE"),
        (D, "Trois ans."),
        (C, "JULIETTE"),
        (D, "D\u{e9}j\u{e0}."),
        (H, "SC\u{c8}NE 2"),
        (C, "ARMAND"),
        (D, "La cave."),
    ];
    let mut s = Script::from_paras(rows.iter().map(|(e, t)| Para::new(*e, *t)).collect()).unwrap();
    s.paras[0].structure.push(StructurePoint::new(StructureKind::Act, "ACTE I", "", None));
    s.paras[12].structure.push(StructurePoint::new(StructureKind::Act, "ACTE II", "", None));
    s.settings.set_theatre_style(TheatreStyle::Centered);
    s
}

fn harness(app: ScriptApp, size: egui::Vec2) -> Window {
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

fn window_on(session: Session, size: egui::Vec2) -> Window {
    let mut app = ScriptApp::new(session);
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = Language::English;
    let mut h = harness(app, size);
    step(&mut h, 5);
    h
}

fn play() -> Window {
    window_on(Session::new(play_script()), egui::vec2(1400.0, 900.0))
}

fn click_at(h: &mut Window, at: Pos2) {
    for down in [true, false] {
        h.state_mut().synthetic.push(Event::PointerMoved(at));
        h.state_mut().synthetic.push(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Default::default() });
        step(h, 2);
    }
}

fn rect_of(hits: &[(usize, Rect)], index: usize) -> Rect {
    hits.iter().find(|(i, _)| *i == index).map(|(_, r)| *r).unwrap_or_else(|| panic!("nothing drawn for {index}"))
}

fn scene_at_caret(h: &Window) -> Option<usize> {
    h.state().session.script.scene_of(h.state().session.sel.focus.para)
}

fn labelled(h: &Window, text: &str) -> bool {
    h.root().children_recursive().any(|n| n.accesskit_node().label().is_some_and(|l| l.as_str() == text))
}

fn open_view_menu(h: &mut Window) {
    h.get_by_label("View").click();
    step(h, 3);
}

#[test]
fn a_film_has_no_theatre_views_and_no_way_to_turn_them_on() {
    let mut h = window_on(Session::sample(), egui::vec2(1400.0, 900.0));
    assert_eq!(theatre_ui::shown(h.state()), theatre_ui::Shown::default());
    let hits = &h.state().theatre_ui.hits;
    assert!(hits.ribbon.is_empty() && hits.cast.is_empty() && hits.stage.is_empty());
    assert_eq!(h.state().theatre_ui.derivations, 0, "nothing is derived for a film");
    let err = h.state_mut().execute("ui.theatre.ribbon", json!({})).unwrap_err();
    assert!(err.to_string().contains("not a theatre document"), "{err}");
    assert!(!scriptcraft_ui_egui::palette::commands(h.state()).iter().any(|(_, id, ..)| id.starts_with("ui.theatre.")), "no palette entry");
    let listed = h.state().describe_commands();
    assert!(
        listed.as_array().unwrap().iter().filter(|c| c["id"].as_str().is_some_and(|i| i.starts_with("ui.theatre."))).all(|c| c["enabled"] == false)
    );
    open_view_menu(&mut h);
    assert!(labelled(&h, "Story Map"), "the View menu is open");
    assert!(!labelled(&h, "Act and Scene Ribbon") && !labelled(&h, "Cast Column") && !labelled(&h, "Who Is on Stage?"));

    h.state_mut().execute("template.apply", json!({"template": "theatre-fr"})).unwrap();
    step(&mut h, 3);
    assert!(theatre_ui::shown(h.state()).any(), "the same window shows them once the document is a play");
    assert!(!h.state().theatre_ui.hits.ribbon.is_empty());
}

#[test]
fn a_play_offers_the_three_views_and_each_is_hidden_on_its_own() {
    let mut h = play();
    let on = theatre_ui::shown(h.state());
    assert_eq!((on.ribbon, on.cast, on.stage), (true, true, false), "the ribbon and the cast by default");
    assert_eq!(h.state().theatre_ui.hits.ribbon.len(), 4);
    assert_eq!(h.state().theatre_ui.hits.cast.len(), 3);
    assert!(h.state().theatre_ui.hits.stage.is_empty());

    open_view_menu(&mut h);
    for label in ["Act and Scene Ribbon", "Cast Column", "Who Is on Stage?"] {
        assert!(labelled(&h, label), "{label} is in the View menu");
    }
    let palette = scriptcraft_ui_egui::palette::commands(h.state());
    for id in ["ui.theatre.ribbon", "ui.theatre.cast", "ui.theatre.stage"] {
        assert!(palette.iter().any(|(_, i, _, enabled)| *i == id && *enabled), "{id} is in the palette");
    }

    h.state_mut().execute("ui.theatre.stage", json!({})).unwrap();
    h.state_mut().execute("ui.theatre.ribbon", json!({"on": false})).unwrap();
    step(&mut h, 3);
    let hits = &h.state().theatre_ui.hits;
    assert_eq!((hits.ribbon.len(), hits.cast.len(), hits.stage.len()), (0, 3, 4), "only the ribbon went");
    h.state_mut().execute("ui.theatre.cast", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().theatre_ui.hits.cast.len(), 0);
    assert_eq!(h.state().theatre_ui.hits.stage.len(), 4, "the matrix stays");
    assert!(h.state().session.script.settings.theatre.is_some() && !h.state().session.can_undo(), "toggling a view is not an edit");
}

#[test]
fn a_ribbon_cell_a_matrix_column_and_a_cast_chip_go_to_their_scene() {
    let mut h = play();
    h.state_mut().execute("ui.theatre.stage", json!({"on": true})).unwrap();
    h.state_mut().execute("ui.view.cards", json!({})).unwrap();
    step(&mut h, 3);
    let (hits, after) = (h.state().theatre_ui.hits.ribbon.clone(), scene_at_caret(&h));
    assert_eq!(after, Some(0));

    click_at(&mut h, rect_of(&hits, 2).center());
    assert_eq!(scene_at_caret(&h), Some(2), "the ribbon cell");
    assert_eq!(h.state().view, View::Cards, "a ribbon click selects the scene and stays in Plan");

    let column = rect_of(&h.state().theatre_ui.hits.stage.clone(), 1);
    click_at(&mut h, column.center_top() + egui::vec2(0.0, 8.0));
    assert_eq!(scene_at_caret(&h), Some(1), "the matrix column");

    let juliette = rect_of(&h.state().theatre_ui.hits.cast.clone(), 2).center();
    click_at(&mut h, juliette);
    assert_eq!(h.state().theatre_ui.focus.as_deref(), Some("cue:JULIETTE"));
    h.get_by_label("2.1").click();
    step(&mut h, 3);
    assert_eq!(scene_at_caret(&h), Some(2), "her chip for act 2, scene 1");
}

#[test]
fn the_views_count_speeches_and_scenes_by_role_across_the_play() {
    let mut h = play();
    let views = theatre_ui::views(h.state_mut()).unwrap();
    let by_name = |n: &str| views.roles.iter().find(|r| r.name == n).unwrap();
    assert_eq!((by_name("LA COMTESSE").speeches, by_name("LA COMTESSE").scenes.clone()), (3, vec![0, 2]), "the (V.O.) cue is the same role");
    assert_eq!((by_name("ARMAND").speeches, by_name("ARMAND").scenes.clone()), (3, vec![0, 1, 3]));
    assert_eq!((by_name("JULIETTE").speeches, by_name("JULIETTE").scenes.clone()), (2, vec![1, 2]));
    assert_eq!(views.acts.iter().map(|a| a.scenes.len()).collect::<Vec<_>>(), [2, 2]);
    let scene0: Vec<_> = views.scenes[0].cast.iter().map(|c| (views.roles[c.role].name.as_str(), c.speeches)).collect();
    assert_eq!(scene0, [("LA COMTESSE", 2), ("ARMAND", 1)], "a scene with a repeated speaker lists it once");
}

#[test]
fn picking_a_role_twice_clears_it() {
    let mut h = play();
    let row = rect_of(&h.state().theatre_ui.hits.cast.clone(), 0).center();
    click_at(&mut h, row);
    assert_eq!(h.state().theatre_ui.focus.as_deref(), Some("cue:LA COMTESSE"));
    let row = rect_of(&h.state().theatre_ui.hits.cast.clone(), 0).center();
    click_at(&mut h, row);
    assert_eq!(h.state().theatre_ui.focus, None);
}

#[test]
fn the_views_are_derived_once_per_revision_and_not_once_per_frame() {
    let mut h = play();
    step(&mut h, 20);
    assert_eq!(h.state().theatre_ui.derivations, 1, "twenty frames, one derivation");
    h.state_mut().execute("ui.theatre.stage", json!({})).unwrap();
    h.state_mut().execute("ui.theatre.cast", json!({})).unwrap();
    step(&mut h, 5);
    assert_eq!(h.state().theatre_ui.derivations, 1, "showing or hiding a view reads the same copy");
    h.state_mut().execute("caret.set", json!({"para": 4, "off": 0})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "x"})).unwrap();
    step(&mut h, 5);
    assert_eq!(h.state().theatre_ui.derivations, 2, "an edit derives again, once");
}

#[test]
fn a_new_cue_shows_up_at_once() {
    let mut h = play();
    assert_eq!(h.state().theatre_ui.hits.cast.len(), 3);
    let last = h.state().session.script.paras.len() - 1;
    h.state_mut().execute("caret.set", json!({"para": last, "off": 0})).unwrap();
    h.state_mut().execute("text.enter", json!({})).unwrap();
    h.state_mut().execute("element.set", json!({"element": "character"})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Marguerite"})).unwrap();
    step(&mut h, 4);
    assert_eq!(h.state().theatre_ui.hits.cast.len(), 4, "MARGUERITE joined the cast column");
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-theatre-views-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(dir: &Path) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(play_script())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app
}

#[test]
fn the_choice_of_views_survives_a_settings_round_trip() {
    let dir = scratch("roundtrip");
    let mut h = harness(app_in(&dir), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("ui.theatre.cast", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.theatre.stage", json!({"on": true})).unwrap();
    step(&mut h, 3);
    h.state_mut().on_exit();
    drop(h);
    let mut h = harness(app_in(&dir), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    let on = theatre_ui::shown(h.state());
    assert_eq!((on.ribbon, on.cast, on.stage), (true, false, true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_theatre_views -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the theatre views"]
fn renders_the_theatre_views_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let long = |lang: Language, size: egui::Vec2| {
        let mut app = ScriptApp::new(Session::new(long_play(5, 6, 14)));
        app.dialogs = false;
        app.canvas.blink = false;
        app.prefs.appearance.language = lang;
        app.prefs.layout.theatre_stage = true;
        let mut h = harness(app, size);
        step(&mut h, 6);
        h
    };
    let mut h = long(Language::French, egui::vec2(1536.0, 960.0));
    h.state_mut().execute("caret.set", json!({"para": 600, "off": 0})).unwrap();
    step(&mut h, 3);
    shot(&mut h, "theatre-01-trois-vues-clair.png");
    let row = rect_of(&h.state().theatre_ui.hits.cast.clone(), 1).center();
    click_at(&mut h, row);
    shot(&mut h, "theatre-02-role-choisi-clair.png");
    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    shot(&mut h, "theatre-03-trois-vues-sombre.png");
    let mut small = long(Language::French, egui::vec2(1366.0, 768.0));
    small.state_mut().execute("ui.theme.light", json!({})).unwrap();
    shot(&mut small, "theatre-04-1366x768.png");
    let mut film = window_on(Session::sample(), egui::vec2(1536.0, 960.0));
    film.state_mut().prefs.appearance.language = Language::French;
    film.state_mut().execute("ui.theme.light", json!({})).unwrap();
    shot(&mut film, "theatre-05-scenario-sans-vues.png");
    let mut shorter = long(Language::French, egui::vec2(1536.0, 960.0));
    shorter.state_mut().execute("ui.theatre.cast", json!({"on": false})).unwrap();
    shorter.state_mut().execute("ui.theatre.stage", json!({"on": false})).unwrap();
    shot(&mut shorter, "theatre-06-ruban-seul.png");
}

/// A play of `acts` acts of `scenes` scenes, each with `cues` speeches among twenty roles.
fn long_play(acts: usize, scenes: usize, cues: usize) -> Script {
    const ROLES: [&str; 20] = [
        "LA COMTESSE",
        "ARMAND",
        "JULIETTE",
        "LE DUC",
        "\u{c9}LISE",
        "MARGUERITE",
        "PIERROT",
        "COLOMBINE",
        "LE NOTAIRE",
        "LA DUCHESSE",
        "TH\u{c9}ODORE",
        "SYLVAIN",
        "HORTENSE",
        "BASTIEN",
        "LE COCHER",
        "MADAME PERNELLE",
        "CL\u{c9}ANTE",
        "DORINE",
        "VALERE",
        "MARIANE",
    ];
    let mut paras = Vec::new();
    for a in 0..acts {
        for s in 0..scenes {
            paras.push(Para::new(Element::SceneHeading, format!("SC\u{c8}NE {}", s + 1)));
            for c in 0..cues {
                let who = ROLES[(a * 7 + s * 3 + c * c + c) % ROLES.len()];
                paras.push(Para::new(Element::Character, who));
                paras.push(Para::new(Element::Dialogue, "Madame la Comtesse, vous \u{ea}tes en avance sur vos regrets, et moi sur mes excuses."));
            }
        }
    }
    let mut script = Script::from_paras(paras).unwrap();
    let mut at = 0;
    for a in 0..acts {
        script.paras[at].structure.push(StructurePoint::new(
            StructureKind::Act,
            &format!("ACTE {}", ["I", "II", "III", "IV", "V", "VI"][a % 6]),
            "",
            None,
        ));
        at += scenes * (1 + 2 * cues);
    }
    script.settings.set_theatre_style(TheatreStyle::Centered);
    script
}

/// `cargo test -p scriptcraft-ui-egui --test ui_theatre_views -- --ignored --nocapture frame_cost`
#[test]
#[ignore = "measures; prints the cost of the views on a long play"]
fn frame_cost_of_the_views_on_a_long_play() {
    let script = long_play(5, 14, 28);
    let mut session = Session::new(script);
    let pages = session.layout().script_pages();
    let t0 = std::time::Instant::now();
    let derived = scriptcraft_engine::theatre_views::derive(&session.script, &|_| None).unwrap();
    let derive_time = t0.elapsed();
    let mut app = ScriptApp::new(session);
    app.dialogs = false;
    app.canvas.blink = false;
    let mut h = harness(app, egui::vec2(1536.0, 960.0));
    step(&mut h, 6);
    let mean = |h: &mut Window| {
        step(h, 5);
        let t = std::time::Instant::now();
        step(h, 60);
        t.elapsed() / 60
    };
    let all_off = {
        for id in ["ui.theatre.ribbon", "ui.theatre.cast", "ui.theatre.stage"] {
            h.state_mut().execute(id, json!({"on": false})).unwrap();
        }
        mean(&mut h)
    };
    for id in ["ui.theatre.ribbon", "ui.theatre.cast", "ui.theatre.stage"] {
        h.state_mut().execute(id, json!({"on": true})).unwrap();
    }
    let all_on = mean(&mut h);
    println!(
        "pages {pages}, scenes {}, roles {}, derivation {derive_time:?}, frame: views off {all_off:?}, views on {all_on:?}, derivations {}",
        derived.scenes.len(),
        derived.roles.len(),
        h.state().theatre_ui.derivations
    );
}
