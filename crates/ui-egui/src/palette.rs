//! The command palette (Ctrl+K, Cmd+K on macOS): a filtered list of every command the menus offer.
//!
//! Choosing an entry calls [`ScriptApp::run`], the call the menu items and shortcuts make.

use egui::{Align2, Id, Key, Modifiers, Sense, TextEdit, vec2};
use serde_json::{Value, json};

use crate::{ScriptApp, UI_COMMANDS};

const INPUT_ID: &str = "storycraft-palette-input";
const RECENT_KEPT: usize = 8;
const ROW_HEIGHT: f32 = 30.0;

/// What choosing an entry runs: a fixed command with JSON parameters, or one picked from the state
/// (a toggle that is one command when on and another when off).
#[derive(Clone, Copy)]
enum Run {
    Fixed(&'static str, &'static str),
    Pick(fn(&ScriptApp) -> (&'static str, Value)),
}

/// One palette entry. `menu` and `label` are English catalogue keys, shown translated.
#[derive(Clone, Copy)]
struct Entry {
    menu: &'static str,
    label: &'static str,
    run: Run,
    /// Overrides the shortcut looked up from the command id.
    key: &'static str,
}

const fn e(menu: &'static str, label: &'static str, id: &'static str) -> Entry {
    Entry { menu, label, run: Run::Fixed(id, "{}"), key: "" }
}

const fn with(menu: &'static str, label: &'static str, id: &'static str, params: &'static str) -> Entry {
    Entry { menu, label, run: Run::Fixed(id, params), key: "" }
}

const fn keyed(menu: &'static str, label: &'static str, id: &'static str, params: &'static str, key: &'static str) -> Entry {
    Entry { menu, label, run: Run::Fixed(id, params), key }
}

const fn pick(menu: &'static str, label: &'static str, f: fn(&ScriptApp) -> (&'static str, Value)) -> Entry {
    Entry { menu, label, run: Run::Pick(f), key: "" }
}

fn lock_pages(app: &ScriptApp) -> (&'static str, Value) {
    (if app.session.script.settings.pages_locked { "page.unlock" } else { "page.lock" }, json!({}))
}

fn lock_numbers(app: &ScriptApp) -> (&'static str, Value) {
    (if app.session.script.settings.scene_numbers_locked { "scene.unlockNumbers" } else { "scene.lockNumbers" }, json!({}))
}

fn revision_mode(app: &ScriptApp) -> (&'static str, Value) {
    ("revision.mode", json!({"on": !app.session.script.settings.revision.tracking}))
}

fn more_contd(app: &ScriptApp) -> (&'static str, Value) {
    ("settings.set", json!({"moreContd": !app.session.script.settings.more_contd}))
}

fn auto_contd(app: &ScriptApp) -> (&'static str, Value) {
    ("settings.set", json!({"autoContd": !app.session.script.settings.auto_contd}))
}

fn print_title_page(app: &ScriptApp) -> (&'static str, Value) {
    ("settings.set", json!({"titlePage": !app.session.script.settings.title_page}))
}

/// The commands the menus (and toolbar) offer, in menu order. A new menu item belongs here too:
/// the tests compare this table with the `item(...)` calls of the menu code.
const ENTRIES: &[Entry] = &[
    e("File", "New Script", "file.new"),
    e("File", "Open…", "ui.open"),
    e("File", "Import from Word, Celtx or PDF…", "ui.import"),
    e("File", "Open Project…", "ui.openProject"),
    e("File", "Create Enriched Project…", "ui.createProject"),
    e("File", "Restore a Project Backup…", "ui.restoreBackup"),
    e("File", "Close Project", "ui.closeProject"),
    e("File › Open Recent", "Clear Menu", "ui.clearRecent"),
    e("File", "Open Sample Script", "file.sample"),
    e("File", "Save", "ui.save"),
    e("File", "Save As…", "ui.saveAs"),
    e("File", "Print…", "ui.print"),
    e("File", "Export PDF…", "ui.exportPdf"),
    e("File", "Export Final Draft (FDX)…", "ui.exportFdx"),
    e("File", "Export Fountain…", "ui.exportFountain"),
    e("File", "Collaborate…", "ui.collaborate"),
    e("File", "Quit", "ui.quit"),
    e("Edit", "Undo", "edit.undo"),
    e("Edit", "Redo", "edit.redo"),
    e("Edit", "Select All", "select.all"),
    e("Edit", "Find and Replace…", "ui.find"),
    e("Edit › Bookmarks", "Add Bookmark", "bookmark.add"),
    e("Edit › Bookmarks", "Remove Bookmark", "bookmark.remove"),
    e("Edit › Bookmarks", "Show Bookmarks", "ui.bookmarks"),
    e("View", "Page View", "ui.view.page"),
    e("View", "Index Cards", "ui.view.cards"),
    e("View", "Reports", "ui.view.reports"),
    e("View", "Outline", "ui.view.outline"),
    e("View", "Beat Board", "ui.view.beats"),
    e("View", "Story Map", "ui.toggleStoryMap"),
    e("View", "Versions", "ui.versions"),
    e("View", "Act and Scene Ribbon", "ui.theatre.ribbon"),
    e("View", "Cast Column", "ui.theatre.cast"),
    e("View", "Who Is on Stage?", "ui.theatre.stage"),
    e("View", "Speed View (no page breaks)", "ui.view.speed"),
    with("View › Split Screen", "One Pane", "ui.split", r#"{"mode":"off"}"#),
    with("View › Split Screen", "Side by Side", "ui.split", r#"{"mode":"sideBySide"}"#),
    with("View › Split Screen", "Stacked", "ui.split", r#"{"mode":"stacked"}"#),
    e("View", "Navigator", "ui.toggleNavigator"),
    e("View", "Inspector", "ui.toggleInspector"),
    e("View", "Distraction-Free Mode", "ui.distractionFree"),
    with("View › Workspace", "Writing", "ui.mode", r#"{"mode":"writing"}"#),
    with("View › Workspace", "Plan", "ui.mode", r#"{"mode":"plan"}"#),
    with("View › Workspace", "Bible", "ui.mode", r#"{"mode":"bible"}"#),
    with("View › Workspace", "Rehearsal", "ui.mode", r#"{"mode":"rehearsal"}"#),
    e("View", "Scene Numbers", "view.toggleSceneNumbers"),
    e("View", "Dark Mode", "ui.theme.toggle"),
    e("View", "Show AI-Written Text", "ui.ai.provenance"),
    e("View", "Zoom In", "ui.zoomIn"),
    e("View", "Zoom Out", "ui.zoomOut"),
    e("View", "Actual Size", "ui.zoomReset"),
    e("View", "Fit Page Width", "ui.zoomFit"),
    with("View › Language", "English", "ui.language", r#"{"language":"en"}"#),
    with("View › Language", "Français", "ui.language", r#"{"language":"fr"}"#),
    with("View › Language", "Русский", "ui.language", r#"{"language":"ru"}"#),
    keyed("Format", "Scene Heading", "element.set", r#"{"element":"sceneHeading"}"#, "Mod+1"),
    keyed("Format", "Action", "element.set", r#"{"element":"action"}"#, "Mod+2"),
    keyed("Format", "Character", "element.set", r#"{"element":"character"}"#, "Mod+3"),
    keyed("Format", "Parenthetical", "element.set", r#"{"element":"parenthetical"}"#, "Mod+4"),
    keyed("Format", "Dialogue", "element.set", r#"{"element":"dialogue"}"#, "Mod+5"),
    keyed("Format", "Transition", "element.set", r#"{"element":"transition"}"#, "Mod+6"),
    keyed("Format", "Shot", "element.set", r#"{"element":"shot"}"#, "Mod+7"),
    keyed("Format", "General", "element.set", r#"{"element":"general"}"#, "Mod+8"),
    e("Format", "Element Settings…", "ui.elementSettings"),
    e("Format", "Element List on Enter in an Empty Paragraph", "ui.toggleEnterPicker"),
    e("Format", "Bold", "format.bold"),
    e("Format", "Italic", "format.italic"),
    e("Format", "Underline", "format.underline"),
    e("Format", "Plain Text", "format.plain"),
    e("Format", "Dual Dialogue", "dialogue.toggleDual"),
    e("Document", "Title Page…", "ui.titlePage"),
    e("Document", "Page Setup…", "ui.pageSetup"),
    pick("Document", "Revision Mode", revision_mode),
    e("Document", "Revisions…", "ui.revisions"),
    e("Document", "Number Scenes", "scene.numberAll"),
    e("Document", "Remove Scene Numbers", "scene.clearNumbers"),
    e("Document", "Turn the ## sections into scenes", "structure.sectionsToScenes"),
    e("Document", "Move Scene Up", "scene.moveUp"),
    e("Document", "Move Scene Down", "scene.moveDown"),
    pick("Document", "(MORE) and (CONT'D) at Page Breaks", more_contd),
    pick("Document", "Automatic Character (CONT'D)", auto_contd),
    pick("Document", "Print Title Page", print_title_page),
    with("Document › Spelling Language", "Français", "spell.setLanguage", r#"{"lang":"fr"}"#),
    with("Document › Spelling Language", "English", "spell.setLanguage", r#"{"lang":"en"}"#),
    with("Document › Spelling Language", "Follow the Default", "spell.setLanguage", r#"{"lang":"default"}"#),
    with("Document › Speech Layout", "Centred Name", "theatre.setStyle", r#"{"style":"centered"}"#),
    with("Document › Speech Layout", "Inline Name", "theatre.setStyle", r#"{"style":"inline"}"#),
    with("Document › Speech Layout", "Bold Name on Its Own Line", "theatre.setStyle", r#"{"style":"stacked"}"#),
    pick("Production", "Lock Pages", lock_pages),
    e("Production", "Re-lock Pages", "page.relock"),
    pick("Production", "Lock Scene Numbers", lock_numbers),
    e("Production", "Omit Scene", "scene.omit"),
    e("Production", "Restore Omitted Scene", "scene.unomit"),
    e("Tools", "Next Misspelling", "spell.next"),
    e("Tools", "Check Spelling as You Type", "ui.toggleSpelling"),
    with("Tools › Default Spelling Language", "Français", "ui.spellDefault", r#"{"lang":"fr"}"#),
    with("Tools › Default Spelling Language", "English", "ui.spellDefault", r#"{"lang":"en"}"#),
    e("Tools › Script Notes", "Add Script Note…", "ui.addNote"),
    e("Tools › Script Notes", "Next Note", "note.next"),
    e("Tools › Script Notes", "Previous Note", "note.previous"),
    e("Tools › Script Notes", "Show Notes", "ui.notes"),
    e("Tools › Script Notes", "Delete All Notes", "note.deleteAll"),
    e("Tools › Alternate Lines", "Alternate Lines…", "ui.alternates"),
    e("Tools › Alternate Lines", "Add Alternate", "alt.add"),
    e("Tools › Alternate Lines", "Next Alternate", "alt.next"),
    e("Tools › Alternate Lines", "Previous Alternate", "alt.previous"),
    e("Tools › Production Tagging", "Remove Tags from Selection", "tag.remove"),
    e("Tools › Production Tagging", "Highlight Tagged Items", "ui.toggleTags"),
    e("Tools › Production Tagging", "Breakdown Report", "ui.breakdown"),
    e("Tools › Production Tagging", "Export Breakdown (CSV)…", "ui.exportBreakdown"),
    e("Tools › Read Aloud", "Read Aloud…", "ui.readAloud"),
    e("Tools › Read Aloud", "Read from Caret", "speech.play"),
    e("Tools › Read Aloud", "Pause Reading", "speech.pause"),
    e("Tools › Read Aloud", "Stop Reading", "speech.stop"),
    e("Tools", "Dictation…", "ui.dictation"),
    e("Tools › Track Changes", "Track Changes", "track.toggle"),
    with("Tools › Track Changes", "Show Changes…", "ui.trackChanges", r#"{"open":true}"#),
    e("Tools › Track Changes", "Next Change", "track.next"),
    e("Tools › Track Changes", "Previous Change", "track.previous"),
    e("Tools › Track Changes", "Accept Change", "track.accept"),
    e("Tools › Track Changes", "Reject Change", "track.reject"),
    e("Tools › Track Changes", "Accept All Changes", "track.acceptAll"),
    e("Tools › Track Changes", "Reject All Changes", "track.rejectAll"),
    e("Tools", "Compare with Draft…", "ui.compare"),
    e("Tools › AI", "Ask the Assistant…", "ui.ai.ask"),
    e("Tools › AI", "Cancel AI Request", "ui.ai.cancel"),
    e("Tools › AI", "AI Settings…", "ui.ai.settings"),
    with("Tools › AI › Project AI Mode", "Off", "ai.ceiling.set", r#"{"ceiling":"off"}"#),
    with("Tools › AI › Project AI Mode", "Local only", "ai.ceiling.set", r#"{"ceiling":"local_only"}"#),
    with("Tools › AI › Project AI Mode", "Allowed", "ai.ceiling.set", r#"{"ceiling":"allowed"}"#),
    e("Help", "About StoryCraft", "ui.about"),
];

/// Palette state: whether it is open, the query, the highlighted row and the entries used lately.
#[derive(Default)]
pub struct Palette {
    open: bool,
    query: String,
    shown_query: String,
    selected: usize,
    /// Indices into [`ENTRIES`], most recent first. Kept for the session only.
    recent: Vec<usize>,
    /// The widget that had keyboard focus when the palette opened.
    return_focus: Option<Id>,
    just_opened: bool,
    restore: Option<Restore>,
}

impl Palette {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        *self = Palette { open: true, just_opened: true, recent: std::mem::take(&mut self.recent), ..Palette::default() };
    }

    /// The labels (English keys) of the commands run from the palette, most recent first.
    pub fn recent_labels(&self) -> Vec<&'static str> {
        self.recent.iter().filter_map(|i| ENTRIES.get(*i)).map(|e| e.label).collect()
    }

    fn remember(&mut self, entry: usize) {
        self.recent.retain(|i| *i != entry);
        self.recent.insert(0, entry);
        self.recent.truncate(RECENT_KEPT);
    }
}

/// Runs the chosen command and returns the keyboard once the modal layer is gone: egui blocks widgets under a modal.
pub fn restore_focus(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut r) = app.palette.restore.take() else { return };
    if r.wait > 0 {
        r.wait -= 1;
        app.palette.restore = Some(r);
        ctx.request_repaint();
        return;
    }
    ctx.memory_mut(|m| m.request_focus(r.focus));
    if let Some((id, params)) = r.run {
        app.run(id, params);
    }
}

/// What happens once the modal layer is gone: the focus to return, then the chosen command.
struct Restore {
    focus: Id,
    run: Option<(&'static str, Value)>,
    wait: u8,
}

/// An entry as shown now: translated, with its enablement and what it would run.
struct Item {
    entry: usize,
    label: String,
    /// `Fichier › Enregistrer`.
    path: String,
    shortcut: String,
    id: &'static str,
    params: Value,
    /// Why it cannot run now.
    disabled: Option<String>,
}

/// The theatre views belong to a play: another document has no entry for them.
fn offered(app: &ScriptApp, id: &str) -> bool {
    (!crate::theatre_ui::is_toggle(id) || crate::theatre_ui::available(app))
        && (!cfg!(target_arch = "wasm32") || !matches!(id, "ui.openProject" | "ui.createProject" | "ui.closeProject" | "ui.restoreBackup"))
}

fn shortcut_of(app: &ScriptApp, entry: &Entry, id: &str) -> String {
    let key = if !entry.key.is_empty() {
        entry.key
    } else if let Some((_, _, _, k)) = UI_COMMANDS.iter().find(|(c, ..)| *c == id) {
        k
    } else {
        app.session.registry.get(id).map_or("", |c| c.shortcut)
    };
    if key.is_empty() { String::new() } else { crate::chrome::pretty_key(key) }
}

fn disabled_reason(app: &ScriptApp, id: &str) -> Option<String> {
    if id.starts_with("ui.") {
        return (!crate::chrome::project_enabled(app, id)).then(|| app.prefs.appearance.language.text("Not available now").to_string());
    }
    match app.session.registry.get(id) {
        Some(c) => (c.enabled)(&app.session).map(str::to_string),
        None => Some(app.prefs.appearance.language.text("Not available now").to_string()),
    }
}

fn build_items(app: &ScriptApp) -> Vec<Item> {
    let lang = app.prefs.appearance.language;
    let mut items = Vec::with_capacity(ENTRIES.len());
    for (entry, e) in ENTRIES.iter().enumerate() {
        let (id, params) = match e.run {
            Run::Fixed(id, params) => match serde_json::from_str(params) {
                Ok(v) => (id, v),
                // A malformed table row is a bug the `every_entry_has_valid_params` test reports.
                Err(_) => continue,
            },
            Run::Pick(f) => f(app),
        };
        if !offered(app, id) {
            continue;
        }
        let label = lang.text(e.label).to_string();
        let menu: Vec<&str> = e.menu.split(" › ").map(|m| lang.text(m)).collect();
        let path = format!("{} › {label}", menu.join(" › "));
        items.push(Item { entry, label, path, shortcut: shortcut_of(app, e, id), id, params, disabled: disabled_reason(app, id) });
    }
    items
}

/// `text` cut with an ellipsis to fit `width` points; empty when there is no room at all.
fn elide(painter: &egui::Painter, text: &str, font: &egui::FontId, width: f32) -> String {
    let fits = |t: &str| painter.layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE).size().x <= width;
    if fits(text) {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.pop().is_some() {
        let cut: String = chars.iter().collect::<String>() + "…";
        if fits(&cut) {
            return cut;
        }
    }
    String::new()
}

/// What choosing each entry would run now: `(menu path, command id, params, enabled)`.
pub fn commands(app: &ScriptApp) -> Vec<(String, &'static str, Value, bool)> {
    build_items(app).into_iter().map(|i| (i.path, i.id, i.params, i.disabled.is_none())).collect()
}

/// Item indices in display order: with no query the recent ones first, then menu order; otherwise
/// the best matches first, recent ones before the rest on a tie.
fn rank(items: &[Item], query: &str, recent: &[usize]) -> Vec<usize> {
    let position = |entry: usize| recent.iter().position(|r| *r == entry).unwrap_or(usize::MAX);
    let mut hits: Vec<(i32, usize)> =
        items.iter().enumerate().filter_map(|(i, it)| crate::fuzzy::score(query, &it.label, &it.path).map(|s| (s, i))).collect();
    hits.sort_by_key(|(s, i)| (std::cmp::Reverse(*s), position(items[*i].entry), *i));
    hits.into_iter().map(|(_, i)| i).collect()
}

/// Draw the palette when open and act on its keys. Runs first in the frame, so the field takes the
/// keyboard focus from the page before the page reads its keys.
pub fn show(app: &mut ScriptApp, ctx: &egui::Context) {
    if !app.palette.open {
        return;
    }
    if std::mem::take(&mut app.palette.just_opened) {
        app.palette.return_focus = ctx.memory(|m| m.focused());
    }
    let items = build_items(app);
    let (esc, up, down, enter, toggle) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::Escape),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::COMMAND, Key::K),
        )
    });
    let input_id = Id::new(INPUT_ID);

    let lang = app.prefs.appearance.language;
    let mut query = std::mem::take(&mut app.palette.query);
    let mut selected = app.palette.selected;
    let (previous_query, recent) = (app.palette.shown_query.clone(), app.palette.recent.clone());
    let mut chosen: Option<usize> = None;
    let area = egui::Modal::default_area(Id::new("storycraft-palette")).anchor(Align2::CENTER_TOP, vec2(0.0, 90.0));
    let modal = egui::Modal::new(Id::new("storycraft-palette")).area(area).show(ctx, |ui| {
        ui.set_width(600.0);
        let field = ui.add(TextEdit::singleline(&mut query).id(input_id).desired_width(f32::INFINITY).hint_text(lang.text("Type a command…")));
        if !field.has_focus() {
            field.request_focus();
        }
        let hits = rank(&items, &query, &recent);
        if query != previous_query {
            selected = 0;
        }
        let last = hits.len().saturating_sub(1);
        if down {
            selected = if selected >= last { 0 } else { selected + 1 };
        }
        if up {
            selected = if selected == 0 { last } else { selected - 1 };
        }
        selected = selected.min(last);
        if enter {
            chosen = hits.get(selected).copied();
        }
        ui.add_space(6.0);
        if hits.is_empty() {
            ui.label(egui::RichText::new(lang.text("No matching command")).weak());
        }
        let moved = up || down || query != previous_query;
        egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
            for (pos, &i) in hits.iter().enumerate() {
                let it = &items[i];
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, it.disabled.is_none(), &it.label));
                if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                    selected = pos;
                }
                if response.clicked() {
                    chosen = Some(i);
                }
                if pos == selected {
                    ui.painter().rect_filled(rect, 4.0, ui.visuals().selection.bg_fill);
                    if moved {
                        response.scroll_to_me(None);
                    }
                }
                let (strong, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
                let main = match (pos == selected, it.disabled.is_some()) {
                    (true, false) => ui.visuals().selection.stroke.color,
                    (true, true) => ui.visuals().selection.stroke.color.gamma_multiply(0.75),
                    (false, false) => strong,
                    (false, true) => weak,
                };
                let font = egui::TextStyle::Body.resolve(ui.style());
                let small = egui::TextStyle::Small.resolve(ui.style());
                let at = rect.left_center() + vec2(8.0, 0.0);
                let label = ui.painter().text(at, Align2::LEFT_CENTER, &it.label, font, main);
                let side = match (pos == selected, it.disabled.is_some()) {
                    (true, _) => main.gamma_multiply(0.8),
                    (false, _) => weak,
                };
                let keys = ui.painter().text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, &it.shortcut, small.clone(), side);
                let room = keys.left() - label.right() - 24.0;
                let path = elide(ui.painter(), &it.path, &small, room);
                ui.painter().text(egui::pos2(label.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, path, small, side);
            }
        });
    });

    app.palette.query = query.clone();
    app.palette.shown_query = query;
    app.palette.selected = selected;
    let mut close = esc || toggle || modal.should_close();
    let mut run: Option<(&'static str, Value)> = None;
    if let Some(i) = chosen {
        let it = &items[i];
        match &it.disabled {
            None => {
                close = true;
                app.palette.remember(it.entry);
                run = Some((it.id, it.params.clone()));
            }
            Some(why) => app.set_status(lang.format("{label}: {why}", &[("label", it.label.clone()), ("why", lang.text(why).to_string())])),
        }
    }
    if close {
        app.palette.open = false;
        let page = crate::canvas::canvas_id_for(app.split.focus.min(1));
        let back = app.palette.return_focus.take().unwrap_or(page);
        app.palette.restore = Some(Restore { focus: if run.is_some() { page } else { back }, run: run.take(), wait: 1 });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use scriptcraft_engine::Session;

    use super::*;
    use crate::i18n::Language;

    fn app() -> ScriptApp {
        ScriptApp::new(Session::new(Default::default()))
    }

    fn ids() -> BTreeSet<&'static str> {
        ENTRIES.iter().filter_map(|e| if let Run::Fixed(id, _) = e.run { Some(id) } else { None }).collect()
    }

    /// `ui.*` commands that are not in a menu (or need parameters a palette cannot ask for).
    const NOT_OFFERED: &[&str] = &[
        "ui.palette",
        "ui.theme.dark",
        "ui.theme.light",
        "ui.splitView",
        "ui.focusPane",
        "ui.editBeat",
        "ui.openRecent",
        "ui.printNow",
        "ui.compareWindow",
    ];

    #[test]
    fn every_entry_runs_a_command_that_exists() {
        let app = app();
        for item in build_items(&app) {
            let in_ui = UI_COMMANDS.iter().any(|(c, ..)| *c == item.id);
            let known = in_ui || app.session.registry.get(item.id).is_some();
            assert!(known, "{} runs unknown command {}", item.path, item.id);
        }
    }

    #[test]
    fn every_ui_command_is_offered_or_listed_as_not_offered() {
        let offered = ids();
        let picked: BTreeSet<&str> = build_items(&app()).iter().map(|i| i.id).collect();
        for (id, ..) in UI_COMMANDS {
            assert!(offered.contains(id) || picked.contains(id) || NOT_OFFERED.contains(id), "{id} is in neither the palette nor NOT_OFFERED");
        }
    }

    /// Command ids a menu source passes to `item(..)`, `menu_item(..)`, `check(..)` or `app.run("id"`.
    fn menu_command_ids(source: &str) -> BTreeSet<String> {
        let flat = source.split_whitespace().collect::<Vec<_>>().join(" ");
        let is_id =
            |s: &str| s.contains('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') && s.starts_with(|c: char| c.is_ascii_lowercase());
        let mut ids = BTreeSet::new();
        for call in ["item(", "menu_item(", "check(", "app.run("] {
            for (at, _) in flat.match_indices(call) {
                let before = flat[..at].chars().next_back();
                if call != "app.run(" && before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let (mut depth, mut in_str, mut lit) = (1, false, String::new());
                for c in flat[at + call.len()..].chars() {
                    if in_str {
                        if c == '"' {
                            in_str = false;
                            if is_id(&lit) {
                                ids.insert(lit.clone());
                            }
                            lit.clear();
                        } else {
                            lit.push(c);
                        }
                    } else {
                        match c {
                            '"' => in_str = true,
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            _ => {}
                        }
                        if depth == 0 {
                            break;
                        }
                    }
                }
            }
        }
        ids
    }

    /// Menu and dialog commands that are not palette entries: parameters from a dialog, dynamic submenus.
    const NOT_PALETTE: &[&str] = &[
        "tag.add",
        "note.delete",
        "note.goto",
        "note.edit",
        "note.add",
        "edit.find",
        "edit.replace",
        "ui.splitView",
        "ui.openRecent",
        "title.setLines",
        "title.set",
        "template.new",
        "template.apply",
        "structure.add",
        "settings.resetElements",
        "settings.element",
        "scene.goto",
        "caret.set",
        "bookmark.goto",
        "bookmark.next",
        "bookmark.previous",
        "ui.palette",
        // The other branch of a toggle whose entry picks by state.
        "page.unlock",
        "scene.unlockNumbers",
    ];

    #[test]
    fn the_scanner_sees_wrapped_check_and_non_literal_calls() {
        let src = "item(app, ui, &undo,\n    \"edit.undo\", \"Mod+Z\");\ncheck(app, ui, \"A (b)\", on,\n    \"ui.one\", json!({}));\nitem(app, ui, \"X\", \"x.two\", \"\");\nbefore_item(app, ui, \"no.pe\");";
        let ids: Vec<String> = menu_command_ids(src).into_iter().collect();
        assert_eq!(ids, ["edit.undo", "ui.one", "x.two"]);
    }

    #[test]
    fn a_menu_item_without_a_palette_entry_is_reported() {
        let src = "check(app, ui, \"New thing\", false,\n  \"view.brandNew\", json!({}));";
        let known = ids();
        let missing: Vec<String> =
            menu_command_ids(src).into_iter().filter(|id| !known.contains(id.as_str()) && !NOT_PALETTE.contains(&id.as_str())).collect();
        assert_eq!(missing, ["view.brandNew"]);
    }

    #[test]
    fn every_menu_command_is_a_palette_entry_or_listed() {
        let offered: BTreeSet<String> = build_items(&app()).iter().map(|i| i.id.to_string()).chain(ids().iter().map(|s| s.to_string())).collect();
        let mut seen = 0;
        for source in [
            include_str!("chrome.rs"),
            include_str!("annotations.rs"),
            include_str!("drafts.rs"),
            include_str!("bookmarks.rs"),
            include_str!("ai_ui/menu.rs"),
        ] {
            for id in menu_command_ids(source) {
                assert!(offered.contains(&id) || NOT_PALETTE.contains(&id.as_str()), "menu command {id} is not a palette entry");
                seen += 1;
            }
        }
        assert!(seen > 60, "the scan found only {seen} ids");
    }

    #[test]
    fn labels_and_menu_names_are_in_every_catalogue() {
        let catalogs: Vec<(&str, BTreeMap<String, String>)> =
            [("fr", include_str!("../locales/fr.json")), ("ru", include_str!("../locales/ru.json"))]
                .into_iter()
                .map(|(n, s)| (n, serde_json::from_str(s).unwrap()))
                .collect();
        let names = ["English", "Français", "Русский"];
        for e in ENTRIES {
            let keys = e.menu.split(" › ").chain(std::iter::once(e.label)).filter(|k| !names.contains(k));
            for key in keys {
                for (lang, catalog) in &catalogs {
                    assert!(catalog.contains_key(key), "{lang}.json has no `{key}`");
                }
            }
        }
    }

    #[test]
    fn every_entry_has_valid_params() {
        for e in ENTRIES {
            if let Run::Fixed(id, params) = e.run {
                assert!(serde_json::from_str::<Value>(params).is_ok_and(|v| v.is_object()), "{id}: bad params {params}");
            }
        }
        let theatre = crate::theatre_ui::COMMANDS.len();
        assert_eq!(build_items(&app()).len(), ENTRIES.len() - theatre, "an entry was dropped");
    }

    #[test]
    fn project_commands_are_greyed_like_the_file_menu() {
        let by_id = |id: &str| build_items(&app()).into_iter().find(|i| i.id == id).map(|i| i.disabled.is_none());
        assert_eq!(by_id("ui.closeProject"), Some(false), "no project to close");
        assert_eq!(by_id("ui.openProject"), Some(true));
        assert_eq!(by_id("ui.createProject"), Some(true));
    }

    #[test]
    fn element_and_language_entries_follow_the_enums_the_menus_loop_over() {
        let app = app();
        let cmds = commands(&app);
        for (e, key) in scriptcraft_doc::Element::ALL.iter().zip(crate::chrome::ELEMENT_KEYS) {
            let entry = ENTRIES.iter().find(|x| x.label == e.name()).unwrap();
            assert!(
                matches!(entry.run, Run::Fixed("element.set", p) if p == json!({"element": e.id()}).to_string().replace(' ', "")),
                "{}",
                e.name()
            );
            assert_eq!(entry.key, key);
        }
        for l in Language::ALL {
            let want = ("ui.language", json!({"language": l.code()}));
            assert!(cmds.iter().any(|(_, id, p, _)| (*id, p) == (want.0, &want.1)), "no entry for {}", l.name());
        }
    }

    #[test]
    fn no_two_entries_share_a_menu_and_label() {
        let mut seen = BTreeSet::new();
        for e in ENTRIES {
            assert!(seen.insert((e.menu, e.label)), "{} › {} twice", e.menu, e.label);
        }
    }

    #[test]
    fn menu_paths_read_in_the_ui_language() {
        let mut app = app();
        app.prefs.appearance.language = Language::French;
        let save = build_items(&app).into_iter().find(|i| i.id == "ui.save").unwrap();
        assert_eq!(save.path, "Fichier › Enregistrer");
        assert_eq!(save.shortcut, crate::chrome::pretty_key("Mod+S"));
    }

    #[test]
    fn recent_entries_come_first_when_the_query_is_empty() {
        let items = build_items(&app());
        let save = items.iter().position(|i| i.id == "ui.save").unwrap();
        let bold = items.iter().position(|i| i.id == "format.bold").unwrap();
        let order = rank(&items, "", &[items[bold].entry, items[save].entry]);
        assert_eq!(&order[..2], &[bold, save]);
        assert_eq!(order.len(), items.len());
        assert_eq!(rank(&items, "", &[])[0], 0, "menu order without recents");
    }

    #[test]
    fn a_query_ranks_the_exact_command_first() {
        let mut app = app();
        app.prefs.appearance.language = Language::French;
        let items = build_items(&app);
        let top = rank(&items, "enreg", &[]);
        assert_eq!(items[top[0]].id, "ui.save");
        assert!(rank(&items, "zzzzqq", &[]).is_empty());
    }
}
