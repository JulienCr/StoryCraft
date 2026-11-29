//! The theatre views of a play (SC-012c): a ribbon of acts and scenes, the cast column and the
//! « Qui est en scène ? » matrix. Each is shown or hidden on its own, in a play only.
//!
//! They only read the document: [`views`] derives the acts, scenes and roles once per document
//! revision (and per bible copy), and the three panels draw from that copy. A scene or act click
//! goes through `scene.goto` and `structure.goto`, like the Navigator and the story map.

mod cast;
mod ribbon;
mod stage;

use std::sync::Arc;

use egui::{Color32, Rect, Ui, UiBuilder};
use scriptcraft_engine::CmdError;
use scriptcraft_engine::theatre_views::{Identity, StageScene, TheatreViews, derive};
use serde_json::{Value, json};

use crate::ScriptApp;
use crate::theme::Tokens;

/// The copy of the bible that named roles last time: absent without a project, and on the web.
#[cfg(not(target_arch = "wasm32"))]
type BibleCopy = Arc<storycraft_bible::Bible>;
#[cfg(target_arch = "wasm32")]
type BibleCopy = Arc<()>;

/// What the three views remember between frames.
#[derive(Default)]
pub struct State {
    cache: Option<Cache>,
    /// How many times the views were derived, for tests.
    pub derivations: usize,
    /// The role picked in the cast column (its [`scriptcraft_engine::theatre_views::Role::key`]).
    pub focus: Option<String>,
    /// Screen rectangles of the last frame, for tests and agents.
    pub hits: Hits,
    /// The scene the ribbon last followed, so it scrolls only when the caret changes scene.
    followed: Option<usize>,
}

/// What each view drew last frame: ribbon cells and matrix columns by scene index, cast rows by role index.
#[derive(Default)]
pub struct Hits {
    pub ribbon: Vec<(usize, Rect)>,
    pub stage: Vec<(usize, Rect)>,
    pub cast: Vec<(usize, Rect)>,
    /// The ribbon cell drawn as the current scene, if any.
    pub current: Option<usize>,
}

struct Cache {
    revision: u64,
    bible: Option<BibleCopy>,
    views: Option<Arc<TheatreViews>>,
}

/// Which views are on screen now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub ribbon: bool,
    pub cast: bool,
    pub stage: bool,
}

impl Shown {
    pub fn any(self) -> bool {
        self.ribbon || self.cast || self.stage
    }
}

/// The three toggles: command id and the English label of the menu entry and the palette.
pub const COMMANDS: [(&str, &str); 3] =
    [("ui.theatre.ribbon", "Act and Scene Ribbon"), ("ui.theatre.cast", "Cast Column"), ("ui.theatre.stage", "Who Is on Stage?")];

/// The open document is a play: the views and their toggles exist only then.
pub fn available(app: &ScriptApp) -> bool {
    app.session.script.settings.theatre.is_some()
}

/// Whether `id` is the toggle of one of the views.
pub fn is_toggle(id: &str) -> bool {
    COMMANDS.iter().any(|(c, _)| *c == id)
}

/// Which views the settings ask for, whether or not the window can draw them now.
pub fn wanted(app: &ScriptApp) -> Shown {
    let l = &app.prefs.layout;
    Shown { ribbon: l.theatre_ribbon, cast: l.theatre_cast, stage: l.theatre_stage }
}

/// Which views are drawn: those asked for, in a play, while the page area is on screen.
pub fn shown(app: &ScriptApp) -> Shown {
    if !available(app) || app.placeholder.is_some() {
        return Shown::default();
    }
    wanted(app)
}

/// Whether a view needs the bible copy loaded (roles are merged through it).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wants_bible(app: &ScriptApp) -> bool {
    available(app) && wanted(app).any()
}

/// `ui.theatre.*`: show or hide one view (`on` forces it); refused in a script that is not a play.
pub fn toggle(app: &mut ScriptApp, id: &str, p: &Value) -> Result<(), CmdError> {
    if !available(app) {
        return Err(CmdError::Disabled("this is not a theatre document: apply the French Theatre template first".into()));
    }
    let l = &mut app.prefs.layout;
    let flag = match id {
        "ui.theatre.ribbon" => &mut l.theatre_ribbon,
        "ui.theatre.cast" => &mut l.theatre_cast,
        _ => &mut l.theatre_stage,
    };
    *flag = p.get("on").and_then(Value::as_bool).unwrap_or(!*flag);
    Ok(())
}

/// The views as `ui.*` commands report them.
pub fn report(app: &ScriptApp) -> Value {
    let s = shown(app);
    json!({"available": available(app), "ribbon": s.ribbon, "cast": s.cast, "stage": s.stage})
}

#[cfg(not(target_arch = "wasm32"))]
fn bible_copy(app: &ScriptApp) -> Option<BibleCopy> {
    crate::bible_ui::loaded(app)
}

#[cfg(target_arch = "wasm32")]
fn bible_copy(_: &ScriptApp) -> Option<BibleCopy> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn derive_with(app: &ScriptApp, bible: Option<&BibleCopy>) -> Option<TheatreViews> {
    let identify = |cue: &str| {
        let c = bible?.resolve_cue(cue)?;
        Some(Identity { id: c.id.clone(), name: c.name.to_uppercase() })
    };
    derive(&app.session.script, &identify)
}

#[cfg(target_arch = "wasm32")]
fn derive_with(app: &ScriptApp, _: Option<&BibleCopy>) -> Option<TheatreViews> {
    derive(&app.session.script, &|_: &str| None::<Identity>)
}

/// The derived views of the open play, read again only when the script or the bible copy changed.
pub fn views(app: &mut ScriptApp) -> Option<Arc<TheatreViews>> {
    let (revision, bible) = (app.session.revision(), bible_copy(app));
    let same_bible = |c: &Option<BibleCopy>| match (c, &bible) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if let Some(c) = &app.theatre_ui.cache
        && c.revision == revision
        && same_bible(&c.bible)
    {
        return c.views.clone();
    }
    let views = derive_with(app, bible.as_ref()).map(Arc::new);
    app.theatre_ui.derivations += 1;
    app.theatre_ui.cache = Some(Cache { revision, bible, views: views.clone() });
    views
}

/// A role's colour: golden-ratio hues, dimmer on the light theme and brighter on the dark one.
pub(crate) fn role_color(t: &Tokens, index: usize) -> Color32 {
    let hue = (index as f32 * 0.618_034).fract();
    egui::ecolor::Hsva::new(hue, 0.6, if t.dark { 0.92 } else { 0.58 }, 1.0).into()
}

/// Three letters that name a role in a small cell: its first word that is not an article.
pub(crate) fn abbreviation(name: &str) -> String {
    const ARTICLES: [&str; 7] = ["LE", "LA", "LES", "L'", "UN", "UNE", "DU"];
    let words: Vec<&str> = name.split_whitespace().collect();
    let word = words.iter().find(|w| !ARTICLES.contains(&w.to_uppercase().as_str())).or(words.first()).copied().unwrap_or("");
    word.chars().take(3).collect()
}

/// Where a scene is named outside its act: `2.3` for scene 3 of the second titled act, else its label.
pub(crate) fn scene_tag(v: &TheatreViews, s: &StageScene) -> String {
    let titled = v.acts.iter().take(s.act + 1).filter(|a| a.title.is_some()).count();
    match v.acts.get(s.act) {
        Some(a) if a.title.is_some() => format!("{titled}.{}", s.label),
        _ => s.label.clone(),
    }
}

/// Select a scene, as the Navigator does: the view on screen stays.
pub(crate) fn jump_to_scene(app: &mut ScriptApp, index: usize) {
    crate::focus::select_scene(app, index, crate::focus::Reveal::None);
}

/// The views around the page area, then the page area in what is left.
pub fn central(app: &mut ScriptApp, ui: &mut Ui) {
    let s = shown(app);
    let Some(v) = s.any().then(|| views(app)).flatten() else { return crate::split::central(app, ui) };
    app.theatre_ui.hits = Hits::default();
    if s.ribbon {
        ribbon::panel(app, ui, &v);
    }
    if s.stage {
        stage::panel(app, ui, &v);
    }
    if s.cast {
        cast::panel(app, ui, &v);
    }
    let rest = ui.available_rect_before_wrap();
    let mut page = ui.new_child(UiBuilder::new().max_rect(rest));
    crate::split::central(app, &mut page);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_abbreviated_by_its_first_word_that_is_not_an_article() {
        assert_eq!(abbreviation("LA COMTESSE"), "COM");
        assert_eq!(abbreviation("ARMAND"), "ARM");
        assert_eq!(abbreviation("LE"), "LE");
        assert_eq!(abbreviation("\u{c9}LISE"), "\u{c9}LI");
        assert_eq!(abbreviation(""), "");
    }
}
