//! The one way to select a scene from the window. The script's caret owns the selection (it is
//! what undo restores); the "current scene" every view highlights is derived from it, and a
//! scene is named by the id of its heading block, never by its index.
//!
//! A click goes through [`select_scene`] with a [`Reveal`]: the Navigator, the theatre views
//! and the story map only select; a link that means "show me the text" asks for the page.

use serde_json::json;

use crate::ScriptApp;

/// Whether selecting a scene also shows the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    /// Select only: the view on screen stays, and a page already on screen follows the caret.
    None,
    /// Select, then make sure a page view shows the scene.
    Page,
}

/// A scene as the window sees it: its stable id and where it is right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneRef {
    /// The id of the scene's heading block, as the project files key it.
    pub id: String,
    /// Position among the scenes: a locator for this frame only.
    pub index: usize,
    /// Paragraph index of the heading.
    pub para: usize,
}

/// The scene at `index`, if there is one.
pub fn scene_at(app: &ScriptApp, index: usize) -> Option<SceneRef> {
    let para = app.session.script.scenes().get(index)?.para;
    Some(SceneRef { id: app.session.scene_id_of(para)?.to_string(), index, para })
}

/// The scene the caret is in.
pub fn current_scene(app: &ScriptApp) -> Option<SceneRef> {
    scene_at(app, app.session.script.scene_of(app.session.sel.focus.para)?)
}

/// Where the scene `id` is now, if it still exists.
pub fn index_of(app: &ScriptApp, id: &str) -> Option<usize> {
    app.session.script.scenes().iter().position(|s| app.session.scene_id_of(s.para).is_some_and(|i| i.to_string() == id))
}

/// Put the caret on scene `index`.
pub fn select_scene(app: &mut ScriptApp, index: usize, reveal: Reveal) {
    app.run("scene.goto", json!({"index": index}));
    reveal_in(app, reveal);
}

/// Put the caret on structure point `index` (reading order), the act or sequence heading.
pub fn select_point(app: &mut ScriptApp, index: usize, reveal: Reveal) {
    app.run("structure.goto", json!({"index": index}));
    reveal_in(app, reveal);
}

/// A running command already scrolls a page that is on screen; a Bible or Rehearsal screen
/// shows no scene at all, so it gives way to the page.
fn reveal_in(app: &mut ScriptApp, reveal: Reveal) {
    if reveal == Reveal::Page || app.placeholder.is_some() {
        crate::split::show_page(app);
    }
}
