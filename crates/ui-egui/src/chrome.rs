//! Window chrome: menu bar, toolbar, find bar, status bar, navigator, dialogs, shortcuts.

use egui::{Key, Modifiers, RichText, Ui, vec2};
use scriptcraft_doc::{Element, OutlineItem, StructureKind, StructurePoint, TitlePage};
use serde_json::json;

use crate::icons::{self, Icon};
use crate::{ScriptApp, UI_COMMANDS, View};

/// Run the command bound to a shortcut (UI commands first, then the engine registry).
pub fn dispatch_shortcut(app: &mut ScriptApp, key: Key, m: Modifiers) -> bool {
    let sc = crate::canvas::shortcut(key, m);
    // Clipboard shortcuts arrive as Copy/Cut/Paste events.
    if matches!(sc.as_str(), "Mod+C" | "Mod+X" | "Mod+V") {
        return false;
    }
    if let Some((id, ..)) = UI_COMMANDS.iter().find(|(_, _, _, k)| !k.is_empty() && k.eq_ignore_ascii_case(&sc)) {
        app.run(id, json!({}));
        return true;
    }
    let reg = app.session.registry.clone();
    let Some(spec) = reg.by_shortcut(&sc) else { return false };
    // File commands that need a path go through their UI versions (which ask for one).
    let id = match spec.id {
        "file.save" => "ui.save",
        "file.saveAs" => "ui.saveAs",
        "file.exportPdf" => "ui.exportPdf",
        other => other,
    };
    app.run(id, json!({}));
    true
}

/// Shortcuts that work wherever the keyboard focus is (when the page view does not have it).
pub fn global_shortcuts(app: &mut ScriptApp, ctx: &egui::Context) {
    // A page view with the keyboard handles its own keys; so does the open palette.
    if app.palette.is_open() || crate::split::page_has_keys(app, ctx) {
        return;
    }
    let page_focused = (0..2).any(|i| ctx.memory(|m| m.has_focus(crate::canvas::canvas_id_for(i))));
    let keys: Vec<(Key, Modifiers)> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if modifiers.command => Some((*key, *modifiers)),
                _ => None,
            })
            .collect()
    });
    let editing = ctx.memory(|m| m.focused().is_some()) && !page_focused;
    for (k, m) in keys {
        let sc = crate::canvas::shortcut(k, m);
        // Leave text-editing shortcuts to the focused text field.
        if editing && matches!(sc.as_str(), "Mod+Z" | "Mod+Shift+Z" | "Mod+A" | "Mod+C" | "Mod+X" | "Mod+V" | "Mod+Y") {
            continue;
        }
        dispatch_shortcut(app, k, m);
    }
}

pub(crate) fn item(app: &mut ScriptApp, ui: &mut Ui, label: &str, id: &str, key: &str) {
    let lang = app.prefs.appearance.language;
    let enabled = if id.starts_with("ui.") { true } else { app.session.registry.get(id).is_some_and(|c| (c.enabled)(&app.session).is_none()) };
    let mut b = egui::Button::new(lang.text(label));
    if !key.is_empty() {
        b = b.shortcut_text(pretty_key(key));
    }
    if ui.add_enabled(enabled, b).clicked() {
        app.run(id, json!({}));
        ui.close();
    }
}

/// Whether a project command of the File menu can run now.
pub(crate) fn project_enabled(app: &ScriptApp, id: &str) -> bool {
    let (open, collab) = (app.session.has_project(), app.session.collab.active());
    match id {
        "ui.openProject" => !collab,
        "ui.createProject" => !open && !collab,
        "ui.closeProject" => open,
        "ui.restoreBackup" => open && !collab,
        id if crate::theatre_ui::is_toggle(id) => crate::theatre_ui::available(app),
        _ => true,
    }
}

/// File menu entries of the `.storycraft` project: open, create from the open script, close.
#[cfg(not(target_arch = "wasm32"))]
fn project_items(app: &mut ScriptApp, ui: &mut Ui) {
    for (label, id) in [
        ("Open Project…", "ui.openProject"),
        ("Create Enriched Project…", "ui.createProject"),
        ("Restore a Project Backup…", "ui.restoreBackup"),
        ("Close Project", "ui.closeProject"),
    ] {
        if ui.add_enabled(project_enabled(app, id), egui::Button::new(app.prefs.appearance.language.text(label))).clicked() {
            app.run(id, json!({}));
            ui.close();
        }
    }
}

pub(crate) fn check(app: &mut ScriptApp, ui: &mut Ui, label: &str, on: bool, id: &str, params: serde_json::Value) {
    let lang = app.prefs.appearance.language;
    let mut v = on;
    if ui.checkbox(&mut v, lang.text(label)).clicked() {
        app.run(id, params);
        ui.close();
    }
}

/// `Mod+Shift+S` → `⇧⌘S` on macOS, `Ctrl+Shift+S` elsewhere.
pub fn pretty_key(k: &str) -> String {
    let k = k.split(" / ").next().unwrap_or(k);
    if cfg!(target_os = "macos") {
        let mut mods = String::new();
        let parts: Vec<&str> = k.split('+').collect();
        let (last, rest) = parts.split_last().map_or(("", &[][..]), |(l, r)| (*l, r));
        for p in rest {
            match *p {
                "Alt" => mods.push('⌥'),
                "Shift" => mods.push('⇧'),
                "Mod" => mods.push('⌘'),
                _ => {}
            }
        }
        let last = match last {
            "ArrowUp" => "↑",
            "ArrowDown" => "↓",
            "" => "+",
            l => l,
        };
        format!("{mods}{last}")
    } else {
        k.replace("Mod", "Ctrl")
    }
}

pub(crate) const ELEMENT_KEYS: [&str; 8] = ["Mod+1", "Mod+2", "Mod+3", "Mod+4", "Mod+5", "Mod+6", "Mod+7", "Mod+8"];

pub fn menu_bar(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    egui::Panel::top("menu").frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin::symmetric(8, 3))).show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(lang.text("File"), |ui| {
                item(app, ui, "New Script", "file.new", "Mod+N");
                crate::drafts::new_menu(app, ui);
                item(app, ui, "Open…", "ui.open", "Mod+O");
                item(app, ui, "Import from Word, Celtx or PDF…", "ui.import", "");
                #[cfg(not(target_arch = "wasm32"))]
                project_items(app, ui);
                ui.menu_button(lang.text("Open Recent"), |ui| {
                    let recent = app.prefs.files.recent.clone();
                    if recent.is_empty() {
                        ui.label(RichText::new(lang.text("No recent files")).italics());
                    }
                    for p in recent {
                        let name = std::path::Path::new(&p).file_name().and_then(|n| n.to_str()).unwrap_or(&p).to_string();
                        if ui.button(name).on_hover_text(&p).clicked() {
                            app.run("ui.openRecent", json!({"path": p}));
                            ui.close();
                        }
                    }
                    ui.separator();
                    item(app, ui, "Clear Menu", "ui.clearRecent", "");
                });
                item(app, ui, "Open Sample Script", "file.sample", "");
                ui.separator();
                item(app, ui, "Save", "ui.save", "Mod+S");
                item(app, ui, "Save As…", "ui.saveAs", "Mod+Shift+S");
                ui.separator();
                item(app, ui, "Print…", "ui.print", "Mod+P");
                item(app, ui, "Export PDF…", "ui.exportPdf", "");
                item(app, ui, "Export Final Draft (FDX)…", "ui.exportFdx", "");
                item(app, ui, "Export Fountain…", "ui.exportFountain", "");
                ui.separator();
                item(app, ui, "Collaborate…", "ui.collaborate", "");
                ui.separator();
                item(app, ui, "Quit", "ui.quit", "Mod+Q");
            });
            ui.menu_button(lang.text("Edit"), |ui| {
                let undo =
                    app.session.undo_label().map_or(lang.text("Undo").to_string(), |l| lang.format("Undo {l}", &[("l", lang.text(l).to_string())]));
                item(app, ui, &undo, "edit.undo", "Mod+Z");
                item(app, ui, "Redo", "edit.redo", "Mod+Shift+Z");
                ui.separator();
                if ui.add(egui::Button::new(lang.text("Cut")).shortcut_text(pretty_key("Mod+X"))).clicked() {
                    if let Ok(v) = app.execute("edit.cut", json!({})) {
                        ui.ctx().copy_text(v["text"].as_str().unwrap_or("").to_string());
                    }
                    ui.close();
                }
                if ui.add(egui::Button::new(lang.text("Copy")).shortcut_text(pretty_key("Mod+C"))).clicked() {
                    if let Ok(v) = app.execute("edit.copy", json!({})) {
                        ui.ctx().copy_text(v["text"].as_str().unwrap_or("").to_string());
                    }
                    ui.close();
                }
                item(app, ui, "Select All", "select.all", "Mod+A");
                ui.separator();
                item(app, ui, "Find and Replace…", "ui.find", "Mod+F");
                ui.separator();
                crate::bookmarks::menu(app, ui);
            });
            ui.menu_button(lang.text("View"), |ui| {
                let v = crate::split::active_view(app);
                check(app, ui, "Page View", v == View::Page, "ui.view.page", json!({}));
                check(app, ui, "Index Cards", v == View::Cards, "ui.view.cards", json!({}));
                check(app, ui, "Reports", v == View::Reports, "ui.view.reports", json!({}));
                check(app, ui, "Outline", v == View::Outline, "ui.view.outline", json!({}));
                check(app, ui, "Beat Board", v == View::BeatBoard, "ui.view.beats", json!({}));
                check(app, ui, "Story Map", app.story_map, "ui.toggleStoryMap", json!({}));
                check(app, ui, "Versions", app.versions_ui.open, "ui.versions", json!({}));
                if crate::theatre_ui::available(app) {
                    let on = crate::theatre_ui::wanted(app);
                    check(app, ui, "Act and Scene Ribbon", on.ribbon, "ui.theatre.ribbon", json!({}));
                    check(app, ui, "Cast Column", on.cast, "ui.theatre.cast", json!({}));
                    check(app, ui, "Who Is on Stage?", on.stage, "ui.theatre.stage", json!({}));
                }
                ui.menu_button(lang.text("Add Structure Point"), |ui| {
                    for k in scriptcraft_doc::StructureKind::ALL {
                        if ui.button(format!("{} Before This Scene", k.label())).clicked() {
                            app.run("structure.add", json!({"kind": k.id()}));
                            ui.close();
                        }
                    }
                });
                check(app, ui, "Speed View (no page breaks)", app.session.speed, "ui.view.speed", json!({}));
                ui.separator();
                ui.menu_button("Split Screen", |ui| {
                    use crate::split::SplitMode;
                    for (label, mode) in [("One Pane", SplitMode::Off), ("Side by Side", SplitMode::SideBySide), ("Stacked", SplitMode::Stacked)] {
                        if ui.radio(app.split.mode == mode, label).clicked() {
                            app.run("ui.split", json!({"mode": mode.id()}));
                            ui.close();
                        }
                    }
                    if app.split.on() {
                        ui.separator();
                        ui.label(RichText::new("Second pane").strong());
                        for (label, v) in [
                            ("Page View", View::Page),
                            ("Index Cards", View::Cards),
                            ("Reports", View::Reports),
                            ("Outline", View::Outline),
                            ("Beat Board", View::BeatBoard),
                        ] {
                            if ui.radio(app.split.second == v, label).clicked() {
                                app.run("ui.splitView", json!({"pane": 1, "view": v.id()}));
                                ui.close();
                            }
                        }
                    }
                });
                ui.separator();
                check(app, ui, "Navigator", app.navigator, "ui.toggleNavigator", json!({}));
                check(app, ui, "Inspector", app.inspector, "ui.toggleInspector", json!({}));
                check(app, ui, "Distraction-Free Mode", !app.navigator && !app.inspector, "ui.distractionFree", json!({}));
                ui.menu_button(lang.text("Workspace"), |ui| {
                    for m in crate::shell::Mode::ALL {
                        if ui.radio(crate::shell::mode(app) == m, lang.text(m.label())).clicked() {
                            app.run("ui.mode", json!({"mode": m.id()}));
                            ui.close();
                        }
                    }
                });
                check(app, ui, "Scene Numbers", app.session.script.settings.show_scene_numbers, "view.toggleSceneNumbers", json!({}));
                check(app, ui, "Dark Mode", app.dark, "ui.theme.toggle", json!({}));
                crate::ai_ui::view_menu(app, ui);
                ui.separator();
                item(app, ui, "Command Palette…", "ui.palette", "Mod+K");
                item(app, ui, "Zoom In", "ui.zoomIn", "Mod+=");
                item(app, ui, "Zoom Out", "ui.zoomOut", "Mod+-");
                item(app, ui, "Actual Size", "ui.zoomReset", "Mod+0");
                item(app, ui, "Fit Page Width", "ui.zoomFit", "Mod+9");
                ui.separator();
                ui.menu_button(lang.text("Language"), |ui| {
                    for &language in crate::i18n::Language::ALL {
                        if ui.selectable_label(lang == language, language.name()).clicked() {
                            app.run("ui.language", json!({"language": language.code()}));
                            ui.close();
                        }
                    }
                });
            });
            ui.menu_button(lang.text("Format"), |ui| {
                let cur = app.session.element();
                for (e, k) in Element::ALL.iter().zip(ELEMENT_KEYS) {
                    let b = egui::Button::selectable(cur == *e, lang.text(e.name())).shortcut_text(pretty_key(k));
                    if ui.add(b).clicked() {
                        app.run("element.set", json!({"element": e.id()}));
                        ui.close();
                    }
                }
                ui.separator();
                item(app, ui, "Element Settings…", "ui.elementSettings", "");
                crate::drafts::apply_menu(app, ui);
                check(app, ui, "Element List on Enter in an Empty Paragraph", app.enter_picker, "ui.toggleEnterPicker", json!({}));
                ui.separator();
                item(app, ui, "Bold", "format.bold", "Mod+B");
                item(app, ui, "Italic", "format.italic", "Mod+I");
                item(app, ui, "Underline", "format.underline", "Mod+U");
                item(app, ui, "Plain Text", "format.plain", "Mod+Shift+T");
                ui.separator();
                item(app, ui, "Dual Dialogue", "dialogue.toggleDual", "Mod+D");
            });
            ui.menu_button(lang.text("Document"), |ui| {
                item(app, ui, "Title Page…", "ui.titlePage", "");
                item(app, ui, "Page Setup…", "ui.pageSetup", "");
                ui.separator();
                let tracking = app.session.script.settings.revision.tracking;
                check(app, ui, "Revision Mode", tracking, "revision.mode", json!({"on": !tracking}));
                item(app, ui, "Revisions…", "ui.revisions", "");
                ui.separator();
                item(app, ui, "Number Scenes", "scene.numberAll", "");
                item(app, ui, "Remove Scene Numbers", "scene.clearNumbers", "");
                item(app, ui, crate::sections_ui::ACTION, "structure.sectionsToScenes", "");
                ui.separator();
                let st = app.session.script.settings.clone();
                check(app, ui, "(MORE) and (CONT'D) at Page Breaks", st.more_contd, "settings.set", json!({"moreContd": !st.more_contd}));
                check(app, ui, "Automatic Character (CONT'D)", st.auto_contd, "settings.set", json!({"autoContd": !st.auto_contd}));
                check(app, ui, "Print Title Page", st.title_page, "settings.set", json!({"titlePage": !st.title_page}));
                ui.separator();
                ui.menu_button(lang.text("Spelling Language"), |ui| {
                    let own = app.session.script.settings.spell_lang.clone();
                    for (code, name) in [("fr", "Français"), ("en", "English")] {
                        check(app, ui, name, own == code, "spell.setLanguage", json!({"lang": code}));
                    }
                    ui.separator();
                    check(app, ui, "Follow the Default", own.is_empty(), "spell.setLanguage", json!({"lang": "default"}));
                });
                if let Some(current) = st.theatre {
                    ui.menu_button(lang.text("Speech Layout"), |ui| {
                        for style in scriptcraft_doc::TheatreStyle::ALL {
                            check(app, ui, style.name(), current == style, "theatre.setStyle", json!({"style": style.id()}));
                        }
                    });
                }
            });
            ui.menu_button(lang.text("Production"), |ui| production_menu(app, ui));
            ui.menu_button(lang.text("Tools"), |ui| {
                item(app, ui, "Next Misspelling", "spell.next", "Mod+;");
                check(app, ui, "Check Spelling as You Type", app.spelling, "ui.toggleSpelling", json!({}));
                ui.menu_button(lang.text("Default Spelling Language"), |ui| {
                    let default = app.prefs.editing.spell_lang.clone();
                    for (code, name) in [("fr", "Français"), ("en", "English")] {
                        check(app, ui, name, default == code, "ui.spellDefault", json!({"lang": code}));
                    }
                });
                ui.label(egui::RichText::new(lang.text("Spelling follows the script's language; Russian words are skipped.")).small().weak());
                crate::annotations::tools_menu(app, ui);
                ui.separator();
                ui.menu_button("Read Aloud", |ui| {
                    item(app, ui, "Read Aloud…", "ui.readAloud", "");
                    let state = app.read_aloud.state;
                    let label = if state == crate::speech::ReadState::Paused { "Resume Reading" } else { "Read from Caret" };
                    item(app, ui, label, "speech.play", "");
                    item(app, ui, "Pause Reading", "speech.pause", "");
                    item(app, ui, "Stop Reading", "speech.stop", "");
                });
                item(app, ui, "Dictation…", "ui.dictation", "");
                crate::drafts::tools_menu(app, ui);
                crate::ai_ui::tools_menu(app, ui);
            });
            ui.menu_button(lang.text("Help"), |ui| {
                item(app, ui, "About StoryCraft", "ui.about", "");
                item(app, ui, "Open Sample Script", "file.sample", "");
            });
        });
    });
}

/// Production: locked pages, locked scene numbers, omitted scenes.
fn production_menu(app: &mut ScriptApp, ui: &mut Ui) {
    let st = app.session.script.settings.clone();
    check(app, ui, "Lock Pages", st.pages_locked, if st.pages_locked { "page.unlock" } else { "page.lock" }, json!({}));
    item(app, ui, "Re-lock Pages", "page.relock", "");
    ui.separator();
    let locked = st.scene_numbers_locked;
    check(app, ui, "Lock Scene Numbers", locked, if locked { "scene.unlockNumbers" } else { "scene.lockNumbers" }, json!({}));
    ui.separator();
    let focus = app.session.sel.focus.para;
    let omitted = app
        .session
        .script
        .scene_of(focus)
        .and_then(|i| app.session.script.scenes().get(i).map(|s| s.para))
        .and_then(|p| app.session.script.para(p))
        .is_some_and(|p| p.omitted);
    if omitted {
        item(app, ui, "Restore Omitted Scene", "scene.unomit", "");
    } else {
        item(app, ui, "Omit Scene", "scene.omit", "");
    }
}

fn sep(ui: &mut Ui) {
    ui.add_space(4.0);
    let t = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, t);
    ui.add_space(4.0);
}

pub fn toolbar(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    egui::Panel::top("toolbar")
        .frame(
            egui::Frame::NONE
                .fill(t.chrome)
                .inner_margin(egui::Margin { left: 10, right: 10, top: 4, bottom: 6 })
                .stroke(egui::Stroke::new(1.0, t.chrome_line)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (icon, tip, id) in [
                    (Icon::New, lang.text("New script"), "file.new"),
                    (Icon::Open, lang.text("Open…"), "ui.open"),
                    (Icon::Save, lang.text("Save"), "ui.save"),
                    (Icon::Pdf, lang.text("Export PDF…"), "ui.exportPdf"),
                ] {
                    if icons::button(ui, icon, lang.text(tip), false).clicked() {
                        app.run(id, json!({}));
                    }
                }
                sep(ui);
                for (icon, tip, id, enabled) in [
                    (Icon::Undo, lang.text("Undo"), "edit.undo", app.session.can_undo()),
                    (Icon::Redo, lang.text("Redo"), "edit.redo", app.session.can_redo()),
                ] {
                    if ui.add_enabled_ui(enabled, |ui| icons::button(ui, icon, lang.text(tip), false)).inner.clicked() {
                        app.run(id, json!({}));
                    }
                }
                sep(ui);
                // The element picker.
                let cur = app.session.element();
                ui.add_space(4.0);
                egui::ComboBox::from_id_salt("element")
                    .width(150.0)
                    .selected_text(RichText::new(lang.text(cur.name())).strong())
                    .show_ui(ui, |ui| {
                        for (e, k) in Element::ALL.iter().zip(ELEMENT_KEYS) {
                            let label = format!("{:<16} {}", lang.text(e.name()), pretty_key(k));
                            if ui.selectable_label(cur == *e, label).clicked() {
                                app.run("element.set", json!({"element": e.id()}));
                            }
                        }
                    })
                    .response
                    .on_hover_text(lang.text("Element of the current paragraph (Enter and Tab change it as you type)"));
                ui.add_space(4.0);
                let fs = scriptcraft_engine::cmd::format::caret_style(&app.session);
                let (a, b) = app.session.sel.ordered();
                let states: Vec<bool> = [scriptcraft_doc::Flag::Bold, scriptcraft_doc::Flag::Italic, scriptcraft_doc::Flag::Underline]
                    .iter()
                    .map(|f| if a == b { fs.get(*f) } else { app.session.script.all_have(a, b, *f) })
                    .collect();
                for (k, (label, tip, id, f)) in [
                    ("B", lang.text("Bold"), "format.bold", scriptcraft_doc::Flag::Bold),
                    ("I", lang.text("Italic"), "format.italic", scriptcraft_doc::Flag::Italic),
                    ("U", lang.text("Underline"), "format.underline", scriptcraft_doc::Flag::Underline),
                ]
                .into_iter()
                .enumerate()
                {
                    let on = states.get(k).copied().unwrap_or(false);
                    let mut text = RichText::new(label).font(crate::canvas::courier_styled(15.0, scriptcraft_doc::Style::PLAIN.with(f, true)));
                    if on {
                        text = text.color(egui::Color32::WHITE);
                    }
                    let resp = ui.add(egui::Button::selectable(on, text).min_size(vec2(26.0, 24.0)));
                    if resp
                        .on_hover_text(format!(
                            "{tip} ({})",
                            pretty_key(match f {
                                scriptcraft_doc::Flag::Bold => "Mod+B",
                                scriptcraft_doc::Flag::Italic => "Mod+I",
                                scriptcraft_doc::Flag::Underline => "Mod+U",
                            })
                        ))
                        .clicked()
                    {
                        app.run(id, json!({}));
                    }
                }
                sep(ui);
                if icons::button(ui, Icon::Dual, lang.text("Dual dialogue"), false).clicked() {
                    app.run("dialogue.toggleDual", json!({}));
                }
                if icons::button(ui, Icon::Numbers, lang.text("Scene numbers"), app.session.script.settings.show_scene_numbers).clicked() {
                    app.run("view.toggleSceneNumbers", json!({}));
                }
                if icons::button(ui, Icon::Title, lang.text("Title page…"), app.title_dialog).clicked() {
                    app.run("ui.titlePage", json!({}));
                }
                if icons::button(ui, Icon::Find, lang.text("Find and replace"), app.find.is_some()).clicked() {
                    if app.find.is_some() {
                        app.find = None;
                    } else {
                        app.run("ui.find", json!({}));
                    }
                }
                sep(ui);
                for (icon, tip, id, v) in [
                    (Icon::Page, lang.text("Page view"), "ui.view.page", View::Page),
                    (Icon::Cards, lang.text("Index cards"), "ui.view.cards", View::Cards),
                    (Icon::Reports, lang.text("Reports"), "ui.view.reports", View::Reports),
                    (Icon::Outline, lang.text("Outline"), "ui.view.outline", View::Outline),
                    (Icon::Beats, lang.text("Beat board"), "ui.view.beats", View::BeatBoard),
                ] {
                    if icons::button(ui, icon, lang.text(tip), app.placeholder.is_none() && crate::split::active_view(app) == v).clicked() {
                        app.run(id, json!({}));
                    }
                }
                if icons::button(ui, Icon::StoryMap, "Story map", app.story_map).clicked() {
                    app.run("ui.toggleStoryMap", json!({}));
                }
                if icons::button(ui, Icon::Split, "Split screen", app.split.on()).clicked() {
                    app.run("ui.split", json!({}));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("+").on_hover_text(lang.text("Zoom in")).clicked() {
                        app.run("ui.zoomIn", json!({}));
                    }
                    ui.label(RichText::new(format!("{:.0}%", app.canvas.zoom * 100.0)).color(t.text_soft).monospace());
                    if ui.small_button("−").on_hover_text(lang.text("Zoom out")).clicked() {
                        app.run("ui.zoomOut", json!({}));
                    }
                });
            });
        });
}

pub fn find_bar(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    let Some(mut f) = app.find.take() else { return };
    let mut close = false;
    egui::Panel::top("find")
        .frame(egui::Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(12, 6)).stroke(egui::Stroke::new(1.0, t.chrome_line)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(lang.text("Find"));
                let r = ui.add(egui::TextEdit::singleline(&mut f.find).desired_width(200.0).hint_text(lang.text("text")));
                if f.focus {
                    r.request_focus();
                    f.focus = false;
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.label(lang.text("Replace with"));
                ui.add(egui::TextEdit::singleline(&mut f.replace).desired_width(160.0));
                ui.checkbox(&mut f.match_case, lang.text("Match case"));
                if ui.button(lang.text("Previous")).clicked() {
                    app.run("edit.find", json!({"text": f.find, "matchCase": f.match_case, "backwards": true}));
                }
                if ui.button(lang.text("Next")).clicked() || enter {
                    app.run("edit.find", json!({"text": f.find, "matchCase": f.match_case}));
                    if enter {
                        r.request_focus();
                    }
                }
                if ui.button(lang.text("Replace")).clicked() {
                    app.run("edit.replace", json!({"find": f.find, "replace": f.replace, "matchCase": f.match_case}));
                }
                if ui.button(lang.text("Replace All")).clicked()
                    && let Ok(v) = app.execute("edit.replaceAll", json!({"find": f.find, "replace": f.replace, "matchCase": f.match_case}))
                {
                    app.set_status(lang.format("Replaced {count} occurrence(s)", &[("count", (v["count"]).to_string())]));
                }
                if ui.button(lang.text("Done")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    close = true;
                }
            });
        });
    if !close {
        app.find = Some(f);
    } else {
        ui.memory_mut(|m| m.request_focus(crate::canvas::canvas_id()));
    }
}

pub fn status_bar(app: &mut ScriptApp, ui: &mut Ui, status: Option<String>) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    let l = app.session.layout();
    let focus = app.session.sel.focus;
    // The printed page number (`12A` with locked pages).
    let page = l.caret(focus).and_then(|c| l.pages.get(c.page)).map_or_else(|| "1".to_string(), |p| p.label.clone());
    let scenes = app.session.script.scenes().len();
    let scene = app.session.script.scene_of(focus.para).map_or("–".to_string(), |s| (s + 1).to_string());
    egui::Panel::bottom("status")
        .frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin::symmetric(12, 4)).stroke(egui::Stroke::new(1.0, t.chrome_line)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let soft = |s: String| RichText::new(s).size(12.0).color(t.text_soft);
                let bible_line = (crate::shell::mode(app) == crate::shell::Mode::Bible).then(|| crate::bible_ui::status_text(app)).flatten();
                if let Some(line) = bible_line {
                    ui.label(soft(line));
                } else {
                    ui.label(RichText::new(lang.text(app.session.element().name())).size(12.0).strong().color(t.accent));
                    ui.label(soft("·".into()));
                    ui.label(soft(lang.format("Page {page} of {total}", &[("page", (page).to_string()), ("total", (l.script_pages()).to_string())])));
                    ui.label(soft("·".into()));
                    ui.label(soft(lang.format("Scene {scene} of {scenes}", &[("scene", (scene).to_string()), ("scenes", (scenes).to_string())])));
                    ui.label(soft("·".into()));
                    ui.label(soft(lang.count(app.session.script.word_count(), "{n} word", "{n} words")));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let state = if app.session.dirty {
                        lang.text("Edited")
                    } else if app.session.path.is_some() {
                        lang.text("Saved")
                    } else {
                        ""
                    };
                    ui.label(soft(lang.text(state).into()));
                    crate::collab_ui::status_badge(app, ui);
                    if let Some(s) = status {
                        let text = lang.status(&s);
                        ui.add(egui::Label::new(RichText::new(&text).size(12.0).color(t.text)).truncate()).on_hover_text(text);
                    }
                });
            });
        });
}

/// Index of the Navigator's Characters tab, which lists the bible.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const NAV_CHARACTERS: usize = 1;

pub fn navigator(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    let panel = egui::Panel::left("navigator")
        .resizable(true)
        .default_size(app.prefs.layout.navigator_width as f32)
        .size_range(*crate::persist::PANEL_WIDTH.start() as f32..=*crate::persist::PANEL_WIDTH.end() as f32)
        .frame(
            egui::Frame::NONE
                .fill(t.panel)
                .inner_margin(egui::Margin { left: 10, right: 12, top: 10, bottom: 8 })
                .stroke(egui::Stroke::new(1.0, t.chrome_line)),
        )
        .show(ui, |ui| {
            ui.label(RichText::new(lang.text("NAVIGATOR")).size(11.0).strong().color(t.text_soft));
            ui.add_space(4.0);
            let tabs: Vec<crate::shell::Tab> = ["Scenes", "Characters", "Notes", "Bookmarks"]
                .iter()
                .map(|n| crate::shell::Tab { label: lang.text(n).to_string(), badge: 0 })
                .collect();
            if let Some(i) = crate::shell::tab_strip(ui, &t, &tabs, app.nav_tab) {
                app.nav_tab = i;
            }
            ui.add_space(6.0);
            if app.nav_tab == 0 && !app.session.script.scenes().is_empty() {
                search_field(app, ui);
                ui.add_space(4.0);
            }
            let l = app.session.layout();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if app.nav_tab == 0 {
                    scenes_tab(app, ui, &l);
                } else if app.nav_tab == 2 {
                    crate::annotations::notes_tab(app, ui);
                } else if app.nav_tab == 3 {
                    crate::bookmarks::tab(app, ui);
                } else if !crate::bible_ui::navigator_tab(app, ui) {
                    let chars = scriptcraft_engine::reports::characters(&app.session.script, &l);
                    for c in chars {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&c.name).strong());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(lang.format(
                                        "{lines} lines · p.{page}",
                                        &[("lines", (c.speeches).to_string()), ("page", c.first_page_label.clone())],
                                    ))
                                    .size(11.0)
                                    .color(t.text_soft),
                                );
                            });
                        });
                    }
                }
            });
        });
    crate::shell::remember_width(&mut app.prefs.layout.navigator_width, panel.response.rect.width());
}

/// The search box of the Scenes tab; Esc empties it.
fn search_field(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    let hint = lang.text("Search…");
    let field = ui.add(egui::TextEdit::singleline(&mut app.nav_search).id_salt("navigator-search").hint_text(hint).desired_width(f32::INFINITY));
    field.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, hint));
    if (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(Key::Escape)) {
        app.nav_search.clear();
    }
}

/// Whether a scene answers a search: every word of the folded `query` is in one of its `fields`
/// (number, heading, summary, tags, cue names), compared without case or accents.
pub(crate) fn scene_matches(query: &str, fields: &[&str]) -> bool {
    let haystack = crate::fuzzy::fold(&fields.join("\n"));
    query.split_whitespace().all(|word| haystack.contains(word))
}

/// One row of the Scenes tab: an outline item and how deep it is drawn.
struct NavRow {
    /// Place of the item in the outline: what `outline.move` calls a position.
    position: usize,
    item: OutlineItem,
    depth: usize,
}

/// The rows to draw, in outline order. Without a search that is every item; with one, the scenes
/// `keep` accepts and the acts, sequences and sections above them.
fn nav_rows(outline: &[OutlineItem], points: &[StructurePoint], searching: bool, keep: impl Fn(usize) -> bool) -> Vec<NavRow> {
    let (mut rows, mut pending, mut scene_depth) = (Vec::new(), Vec::<NavRow>::new(), 0);
    for (position, &item) in outline.iter().enumerate() {
        match item {
            OutlineItem::Point(n) => {
                let level = points.get(n).map_or(1, |p| p.kind.level());
                scene_depth = level;
                let row = NavRow { position, item, depth: level - 1 };
                if searching {
                    pending.retain(|r| r.depth < row.depth);
                    pending.push(row);
                } else {
                    rows.push(row);
                }
            }
            OutlineItem::Scene(n) => {
                if !searching {
                    rows.push(NavRow { position, item, depth: scene_depth });
                } else if keep(n) {
                    rows.append(&mut pending);
                    rows.push(NavRow { position, item, depth: scene_depth });
                }
            }
        }
    }
    rows
}

const NAV_INDENT: f32 = 12.0;

/// The scene being dragged in the Navigator, kept in egui temp data until the pointer is released.
#[derive(Clone)]
struct NavDrag {
    scene: String,
    /// Outline position the drag started from; the engine checks `scene` is still there.
    from: usize,
    label: String,
    cancelled: bool,
}

fn nav_drag_id() -> egui::Id {
    egui::Id::new("navigator-drag")
}

/// What a click on a row selects.
enum Select {
    Scene(usize),
    Point(usize),
}

/// The Scenes tab: acts, sequences and sections with their scenes under them. A scene row drags
/// to rearrange (`outline.move`, guarded by the scene id) unless a search narrows the list.
fn scenes_tab(app: &mut ScriptApp, ui: &mut Ui, l: &scriptcraft_layout::Layout) {
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let scenes = app.session.script.scenes();
    if scenes.is_empty() {
        if crate::sections_ui::plan(app).is_some() {
            ui.label(RichText::new(lang.text("The ## sections are not counted as scenes.")).color(t.text_soft));
            crate::sections_ui::button(app, ui, crate::sections_ui::ACTION);
        } else {
            ui.label(RichText::new(lang.text("No scenes yet. Start a paragraph with INT. or EXT.")).color(t.text_soft));
        }
    }
    let cur = crate::focus::current_scene(app).map(|c| c.index);
    let query = crate::fuzzy::fold(app.nav_search.trim());
    let searching = !query.is_empty();
    let outline = app.session.script.outline();
    let points: Vec<StructurePoint> = app.session.script.structure_points().into_iter().map(|(_, p)| p.clone()).collect();
    let cues: Vec<Vec<String>> =
        if searching { scriptcraft_engine::reports::scenes(&app.session.script, l).into_iter().map(|r| r.characters).collect() } else { Vec::new() };
    let rows = nav_rows(&outline, &points, searching, |n| {
        let Some(sc) = scenes.get(n) else { return false };
        let number = sc.number.clone().unwrap_or_else(|| (n + 1).to_string());
        let (tags, cast) = (sc.tags.join(" "), cues.get(n).map(|c| c.join(" ")).unwrap_or_default());
        scene_matches(&query, &[&number, &sc.heading, &sc.summary, &tags, &cast])
    });
    if rows.is_empty() && !scenes.is_empty() {
        ui.label(RichText::new(lang.text("No scene matches this search.")).color(t.text_soft));
    }
    let drag: Option<NavDrag> = ui.ctx().data(|d| d.get_temp(nav_drag_id())).filter(|_| !searching);
    let list = ui.clip_rect();
    let (mut rects, mut started, mut select) = (Vec::<(usize, egui::Rect)>::new(), None, None);
    let mut highlighted: Option<usize> = None;
    for row in &rows {
        let indent = row.depth as f32 * NAV_INDENT;
        match row.item {
            OutlineItem::Point(n) => {
                let Some(sp) = points.get(n) else { continue };
                let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), egui::Sense::click());
                rects.push((row.position, full));
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &sp.title));
                if resp.hovered() {
                    ui.painter().rect_filled(full, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                let (x, act) = (full.left() + 4.0 + indent, sp.kind == StructureKind::Act);
                let tick = egui::Rect::from_min_size(egui::pos2(x, full.top() + 5.0), vec2(3.0, 12.0));
                ui.painter().rect_filled(tick, 1.5, crate::outline::point_color(sp, t.accent));
                ui.painter().text(
                    egui::pos2(x + 8.0, full.center().y),
                    egui::Align2::LEFT_CENTER,
                    elide(&sp.title.to_uppercase(), ((full.right() - x - 16.0) / 7.0) as usize),
                    egui::FontId::proportional(if act { 12.5 } else { 11.5 }),
                    if act { t.text } else { t.text_soft },
                );
                if resp.clicked() {
                    select = Some(Select::Point(n));
                }
            }
            OutlineItem::Scene(n) => {
                let Some(sc) = scenes.get(n) else { continue };
                let on = cur == Some(n);
                if on {
                    highlighted = Some(n);
                }
                let sense = if searching { egui::Sense::click() } else { egui::Sense::click_and_drag() };
                let height = if sc.summary.is_empty() { 26.0 } else { 42.0 };
                let (full, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
                rects.push((row.position, full));
                let r = egui::Rect::from_min_max(full.min + vec2(indent, 0.0), full.max);
                let num = sc.number.clone().unwrap_or_else(|| (n + 1).to_string());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{num} {}", sc.heading)));
                if searching {
                    resp.clone().on_hover_text(lang.text("Clear the search to rearrange scenes."));
                } else if resp.drag_started()
                    && let Some(id) = app.session.scene_id_of(sc.para)
                {
                    started = Some(NavDrag { scene: id.to_string(), from: row.position, label: format!("{num}  {}", sc.heading), cancelled: false });
                }
                let faded = drag.as_ref().is_some_and(|d| !d.cancelled && d.from == row.position);
                let fill = if faded {
                    t.card.gamma_multiply(0.5)
                } else if on {
                    t.accent.gamma_multiply(0.16)
                } else if resp.hovered() {
                    ui.visuals().widgets.hovered.weak_bg_fill
                } else {
                    egui::Color32::TRANSPARENT
                };
                ui.painter().rect_filled(r, 5.0, fill);
                if let Some(c) = sc.color {
                    let strip = egui::Rect::from_min_size(r.min + vec2(1.0, 4.0), vec2(3.0, r.height() - 8.0));
                    ui.painter().rect_filled(strip, 1.5, crate::cards::card_rgb(c));
                }
                let p = ui.painter();
                p.text(
                    r.left_top() + vec2(8.0, 6.0),
                    egui::Align2::LEFT_TOP,
                    num,
                    egui::FontId::monospace(12.0),
                    if on { t.accent } else { t.text_soft },
                );
                let width = r.width() - 70.0;
                let head = elide(&sc.heading, (width / 6.3) as usize);
                p.text(r.left_top() + vec2(32.0, 6.0), egui::Align2::LEFT_TOP, head, egui::FontId::proportional(12.5), t.text);
                p.text(
                    r.right_top() + vec2(-8.0, 6.0),
                    egui::Align2::RIGHT_TOP,
                    l.page_label_of(sc.para),
                    egui::FontId::proportional(11.0),
                    t.text_soft,
                );
                if !sc.summary.is_empty() {
                    let summary = elide(&sc.summary, (width / 5.6) as usize);
                    p.text(r.left_top() + vec2(32.0, 23.0), egui::Align2::LEFT_TOP, summary, egui::FontId::proportional(11.0), t.text_soft);
                }
                if resp.clicked() {
                    select = Some(Select::Scene(n));
                }
            }
        }
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(crate::reorder::navigator_rows_id(), rects.clone());
        d.insert_temp(crate::reorder::navigator_current_id(), highlighted);
    });
    if let Some(d) = started.or(drag) {
        drive_drag(app, ui, d, &rects, &rows, list);
    }
    match select {
        Some(Select::Scene(n)) => crate::focus::select_scene(app, n, crate::focus::Reveal::None),
        Some(Select::Point(n)) => crate::focus::select_point(app, n, crate::focus::Reveal::None),
        None => {}
    }
}

/// One frame of a Navigator drag: the insertion line under the pointer, the ghost, the scroll near
/// the edges, and on release the guarded `outline.move`. Esc or a release outside the list cancels.
fn drive_drag(app: &mut ScriptApp, ui: &mut Ui, mut d: NavDrag, rects: &[(usize, egui::Rect)], rows: &[NavRow], list: egui::Rect) {
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let pointer = ui.input(|i| i.pointer.latest_pos());
    d.cancelled |= ui.input(|i| i.key_pressed(Key::Escape));
    let (released, down) = ui.input(|i| (i.pointer.any_released(), i.pointer.any_down()));
    if !d.cancelled
        && let Some(q) = pointer
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        paint_ghost(ui, &t, lang, &d.label, q);
        let scroll = crate::reorder::edge_scroll(list, q);
        if scroll != 0.0 {
            ui.scroll_with_delta(vec2(0.0, scroll));
            ui.ctx().request_repaint();
        }
        if list.contains(q) {
            let spans: Vec<egui::Rect> = rects.iter().map(|(_, r)| *r).collect();
            let gap = crate::reorder::gap_at(&spans, q.y);
            let left = spans.first().map(|r| r.left() + 4.0 + landing_depth(rows, d.from, gap) as f32 * NAV_INDENT);
            crate::reorder::paint_line(ui.painter(), &spans, gap, left, t.accent);
            if released && let Some(to) = crate::reorder::target(d.from, gap) {
                let params = json!({"from": d.from, "to": to, "scene": d.scene});
                if app.execute("outline.move", params).is_err() {
                    app.set_status(lang.text("The scene is no longer where you picked it up: nothing was moved."));
                }
            }
        }
    }
    if released || !down {
        ui.ctx().data_mut(|data| data.remove::<NavDrag>(nav_drag_id()));
    } else {
        ui.ctx().data_mut(|data| data.insert_temp(nav_drag_id(), d));
    }
}

/// How deep a scene dropped in `gap` would sit: as deep as the item above the gap (not counting the one being dragged).
fn landing_depth(rows: &[NavRow], from: usize, gap: usize) -> usize {
    let above = rows.iter().take(gap).rfind(|r| r.position != from);
    above.map_or(0, |r| if matches!(r.item, OutlineItem::Point(_)) { r.depth + 1 } else { r.depth })
}

/// A small card that follows the pointer while a scene is dragged.
fn paint_ghost(ui: &Ui, t: &crate::theme::Tokens, lang: crate::i18n::Language, label: &str, pointer: egui::Pos2) {
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("navigator-ghost")));
    let title = painter.layout_no_wrap(elide(label, 34), egui::FontId::proportional(12.5), t.text);
    let note = painter.layout_no_wrap(lang.text("Identities and notes are kept").to_string(), egui::FontId::proportional(10.5), t.text_soft);
    let size = vec2(title.size().x.max(note.size().x) + 16.0, title.size().y + note.size().y + 12.0);
    let card = egui::Rect::from_min_size(pointer + vec2(14.0, 10.0), size);
    painter.rect_filled(card.translate(vec2(1.0, 2.0)), 6.0, egui::Color32::from_black_alpha(40));
    painter.rect_filled(card, 6.0, t.card);
    painter.rect_stroke(card, 6.0, egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
    painter.galley(card.min + vec2(8.0, 5.0), title.clone(), t.text);
    painter.galley(card.min + vec2(8.0, 7.0 + title.size().y), note, t.text_soft);
}

/// Cut `s` to `n` characters with an ellipsis.
pub fn elide(s: &str, n: usize) -> String {
    let n = n.max(4);
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end()) }
}

pub fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    let lang = app.prefs.appearance.language;
    crate::production::dialogs(app, ctx);
    if app.title_dialog {
        let mut open = true;
        let mut tp: TitlePage = app.session.script.title.clone();
        let mut changed = false;
        let mut lines = tp.lines.clone();
        let mut lines_changed = false;
        let mut action: Option<&str> = None;
        egui::Window::new(lang.text("Title Page")).open(&mut open).resizable(false).collapsible(false).default_width(480.0).show(ctx, |ui| {
            if tp.is_free_form() {
                ui.label(RichText::new(lang.text("Free-form title page: each row is one printed line, top to bottom.")).size(11.5));
                ui.add_space(4.0);
                let mut remove = None;
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    egui::Grid::new("tp-lines").num_columns(5).spacing([6.0, 4.0]).show(ui, |ui| {
                        for (i, l) in lines.iter_mut().enumerate() {
                            egui::ComboBox::from_id_salt(("tp-align", i)).width(70.0).selected_text(lang.text(l.align.name())).show_ui(ui, |ui| {
                                for a in [scriptcraft_doc::Align::Left, scriptcraft_doc::Align::Center, scriptcraft_doc::Align::Right] {
                                    lines_changed |= ui.selectable_value(&mut l.align, a, lang.text(a.name())).changed();
                                }
                            });
                            lines_changed |= ui.add_sized([250.0, 22.0], egui::TextEdit::singleline(&mut l.text)).changed();
                            ui.horizontal(|ui| {
                                for (label, on) in [("B", &mut l.style.bold), ("I", &mut l.style.italic), ("U", &mut l.style.underline)] {
                                    if ui.selectable_label(*on, label).clicked() {
                                        *on = !*on;
                                        lines_changed = true;
                                    }
                                }
                            });
                            if ui.small_button(lang.text("Delete")).on_hover_text(lang.text("Delete this line")).clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                });
                if let Some(i) = remove {
                    lines.remove(i);
                    lines_changed = true;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(lang.text("Add Line")).clicked() {
                        lines.push(scriptcraft_doc::TitleLine::new(scriptcraft_doc::Align::Center, ""));
                        lines_changed = true;
                    }
                    if ui.button(lang.text("Use Fields Instead")).on_hover_text(lang.text("Lay out the title page from its fields")).clicked() {
                        action = Some("title.useFields");
                    }
                });
                return;
            }
            egui::Grid::new("tp").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                for (label, field, multi) in [
                    (lang.text("Title"), "title", false),
                    (lang.text("Credit"), "credit", false),
                    (lang.text("Author"), "author", false),
                    (lang.text("Source"), "source", false),
                    (lang.text("Draft date"), "draftDate", false),
                    (lang.text("Contact"), "contact", true),
                    (lang.text("Copyright"), "copyright", false),
                    (lang.text("Notes"), "notes", true),
                ] {
                    ui.label(lang.text(label));
                    let mut v = tp.get(field).unwrap_or("").to_string();
                    let r = if multi {
                        ui.add(egui::TextEdit::multiline(&mut v).desired_rows(2).desired_width(300.0))
                    } else {
                        ui.add(egui::TextEdit::singleline(&mut v).desired_width(300.0))
                    };
                    if r.changed() {
                        tp.set(field, &v);
                        changed = true;
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            if ui.button("Free-Form Layout").on_hover_text("Edit the title page line by line").clicked() {
                action = Some("title.makeFreeForm");
            }
        });
        if changed {
            let fields = serde_json::to_value(&tp).unwrap_or_default();
            app.run("title.set", json!({"fields": fields}));
        }
        if lines_changed {
            app.run("title.setLines", json!({"lines": lines}));
        }
        if let Some(id) = action {
            app.run(id, json!({}));
        }
        app.title_dialog = open;
    }
    if app.element_dialog {
        let mut open = true;
        let mut changes: Vec<serde_json::Value> = Vec::new();
        let mut reset = false;
        egui::Window::new(lang.text("Element Settings"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .pivot(egui::Align2::CENTER_TOP)
            .default_pos(ctx.content_rect().center_top() + vec2(0.0, 110.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(lang.text("Indents in inches from the left edge of the paper; space before in blank lines.")).size(11.5));
                ui.add_space(6.0);
                egui::Grid::new("elements").num_columns(11).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
                    for h in [
                        lang.text("Element"),
                        lang.text("Left"),
                        lang.text("Right"),
                        lang.text("Before"),
                        lang.text("Spacing"),
                        lang.text("Align"),
                        lang.text("Caps"),
                        lang.text("New page"),
                        lang.text("Enter goes to"),
                        lang.text("Tab goes to"),
                        lang.text("Tab when empty"),
                    ] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for e in Element::ALL {
                        let f = app.session.script.settings.elements.get(e);
                        let id = e.id();
                        ui.label(lang.text(e.name()));
                        let (mut l, mut r, mut b, mut caps) = (f.left, f.right, f.before, f.uppercase);
                        let (mut sp, mut np) = (f.spacing, f.new_page);
                        if ui.add(egui::DragValue::new(&mut l).speed(0.05).range(0.0..=8.0).fixed_decimals(2)).changed() {
                            changes.push(json!({"element": id, "left": l}));
                        }
                        if ui.add(egui::DragValue::new(&mut r).speed(0.05).range(0.5..=8.5).fixed_decimals(2)).changed() {
                            changes.push(json!({"element": id, "right": r}));
                        }
                        if ui.add(egui::DragValue::new(&mut b).range(0..=6)).changed() {
                            changes.push(json!({"element": id, "before": b}));
                        }
                        if ui.add(egui::DragValue::new(&mut sp).range(1..=3)).on_hover_text(lang.text("1 = single, 2 = double-spaced")).changed() {
                            changes.push(json!({"element": id, "spacing": sp}));
                        }
                        egui::ComboBox::from_id_salt(("align", id)).width(70.0).selected_text(lang.text(f.align.name())).show_ui(ui, |ui| {
                            for a in [scriptcraft_doc::Align::Left, scriptcraft_doc::Align::Center, scriptcraft_doc::Align::Right] {
                                if ui.selectable_label(f.align == a, lang.text(a.name())).clicked() {
                                    changes.push(json!({"element": id, "align": a.name()}));
                                }
                            }
                        });
                        if ui.checkbox(&mut caps, "").changed() {
                            changes.push(json!({"element": id, "uppercase": caps}));
                        }
                        if ui.checkbox(&mut np, "").on_hover_text("Start each paragraph of this element on a new page").changed() {
                            changes.push(json!({"element": id, "newPage": np}));
                        }
                        for (key, cur) in [("enter", f.enter), ("tab", f.tab), ("tabEmpty", f.tab_empty)] {
                            egui::ComboBox::from_id_salt((key, id)).width(110.0).selected_text(lang.text(cur.name())).show_ui(ui, |ui| {
                                for t in Element::ALL {
                                    if ui.selectable_label(cur == t, lang.text(t.name())).clicked() {
                                        changes.push(json!({"element": id, key: t.id()}));
                                    }
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
                if ui.button(lang.text("Reset to Standard")).clicked() {
                    reset = true;
                }
            });
        for c in changes {
            app.run("settings.element", c);
        }
        if reset {
            app.run("settings.resetElements", json!({}));
        }
        app.element_dialog = open;
    }
    if app.about {
        let mut open = true;
        egui::Window::new(lang.text("About StoryCraft")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.heading("StoryCraft");
            ui.label(lang.format("Version {version}", &[("version", (env!("CARGO_PKG_VERSION")).to_string())]));
            ui.label(lang.text("Open-source screenwriting in pure Rust, by the ArtCraft community."));
            ui.label(lang.text("MIT OR Apache-2.0. Typeface: Courier Badi (SIL Open Font License 1.1)."));
            ui.separator();
            let loc = app.settings_location();
            let settings =
                loc["file"].as_str().map_or_else(|| lang.text("not stored (this run keeps settings in memory)").to_string(), str::to_string);
            ui.label(RichText::new(lang.format("Settings: {settings}", &[("settings", (settings).to_string())])).size(11.5));
            if let Some(rule) = loc["rule"].as_str() {
                ui.label(RichText::new(lang.format("Chosen by: {rule}", &[("rule", (rule).to_string())])).size(11.5));
            }
            if let Some(d) = loc["data"].as_str() {
                ui.label(RichText::new(lang.format("Recovery, backups, dictionary: {d}", &[("d", (d).to_string())])).size(11.5));
            }
            ui.hyperlink_to("getartcraft.com/apps", "https://getartcraft.com/apps");
        });
        app.about = open;
    }
    if let Some(r) = app.recovery_offer.clone() {
        let mut choice = None;
        egui::Window::new(lang.text("Recover unsaved changes?"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let name = r
                    .path
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or(lang.text("an untitled script"))
                    .to_string();
                ui.label(lang.format(
                    "StoryCraft did not close normally. An autosaved copy of {name} ({scenes} scenes) is available.",
                    &[("name", (name).to_string()), ("scenes", (r.script.scenes().len()).to_string())],
                ));
                ui.horizontal(|ui| {
                    if ui.button(lang.text("Recover")).clicked() {
                        choice = Some(true);
                    }
                    if ui.button(lang.text("Discard")).clicked() {
                        choice = Some(false);
                    }
                });
            });
        match choice {
            Some(true) => {
                app.session.replace_script(r.script);
                app.session.path = r.path.map(std::path::PathBuf::from);
                app.session.dirty = true;
                app.recovery_offer = None;
                app.set_status(lang.text("Recovered unsaved changes; save to keep them"));
            }
            Some(false) => {
                app.recovery_offer = None;
                app.clear_recovery();
            }
            None => {}
        }
    }
    if let Some((id, params)) = app.confirm_replace.clone() {
        let mut choice = None;
        egui::Window::new(lang.text("Save changes first?"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(lang.text("This script has unsaved changes."));
                ui.horizontal(|ui| {
                    if ui.button(lang.text("Save")).clicked() {
                        choice = Some(1);
                    }
                    if ui.button(lang.text("Don't Save")).clicked() {
                        choice = Some(2);
                    }
                    if ui.button(lang.text("Cancel")).clicked() {
                        choice = Some(0);
                    }
                });
            });
        if let Some(c) = choice {
            if c == 1 {
                let _ = app.execute("ui.save", json!({}));
            }
            if c == 2 || (c == 1 && !app.session.dirty) {
                let was_dirty = app.session.dirty;
                app.session.dirty = false;
                let _ = app.execute(&id, params);
                // A conversion notice may still be cancelled: the edits are not replaced yet.
                if app.import_ui.is_open() {
                    app.session.dirty = was_dirty;
                }
            }
            app.confirm_replace = None;
        }
    }
    crate::fountain_dialogs::dialogs(app, ctx);
    crate::project_ui::dialogs(app, ctx);
    if app.confirm_close {
        egui::Window::new(lang.text("Save changes?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(
            ctx,
            |ui| {
                ui.label(lang.text("This script has unsaved changes. Save them before closing?"));
                ui.horizontal(|ui| {
                    let save = ui.button(lang.text("Save"));
                    let discard = ui.button(lang.text("Don't Save"));
                    let cancel = ui.button(lang.text("Cancel"));
                    for (n, r) in [(lang.text("Save"), &save), (lang.text("Don't Save"), &discard), (lang.text("Cancel"), &cancel)] {
                        app.dialog_buttons.push((n.to_string(), r.rect));
                    }
                    if save.clicked() {
                        let _ = app.execute("ui.save", json!({}));
                        app.confirm_close = false;
                        if !app.session.dirty && !crate::scene_sheet::has_refused(app) {
                            app.quit_requested = true;
                        }
                    }
                    if discard.clicked() {
                        app.confirm_close = false;
                        app.quit_requested = true;
                    }
                    if cancel.clicked() {
                        app.confirm_close = false;
                    }
                });
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use scriptcraft_doc::{
        OutlineItem::{Point, Scene},
        StructureKind, StructurePoint,
    };

    use super::{nav_rows, scene_matches};
    use crate::fuzzy::fold;

    fn act() -> StructurePoint {
        StructurePoint::new(StructureKind::Act, "Act", "", None)
    }

    fn sequence() -> StructurePoint {
        StructurePoint::new(StructureKind::Sequence, "Sequence", "", None)
    }

    #[test]
    fn a_search_word_may_sit_in_any_field_in_any_case_and_accent() {
        let fields = ["12A", "INT. CAVE - ÉTÉ", "Le héros descend", "flashback", "LA COMTESSE ARMAND"];
        for (query, found) in [("ete", true), ("ÉTÉ", true), ("heros descend", true), ("comtesse", true), ("12a", true), ("flash", true)] {
            assert_eq!(scene_matches(&fold(query), &fields), found, "{query}");
        }
        assert!(!scene_matches(&fold("jardin"), &fields));
        assert!(!scene_matches(&fold("cave jardin"), &fields), "every word must be found");
        assert!(scene_matches("", &fields), "no word is no filter");
    }

    #[test]
    fn a_search_keeps_the_acts_and_sequences_above_the_scenes_it_found() {
        // Act, scene 0, sequence, scene 1, act, scene 2.
        let outline = [Point(0), Scene(0), Point(1), Scene(1), Point(2), Scene(2)];
        let points = [act(), sequence(), act()];
        let positions = |keep: &[usize]| -> Vec<(usize, usize)> {
            nav_rows(&outline, &points, true, |n| keep.contains(&n)).iter().map(|r| (r.position, r.depth)).collect()
        };
        assert_eq!(positions(&[1]), [(0, 0), (2, 1), (3, 2)], "act, sequence, scene 1: scene 0 is left out");
        assert_eq!(positions(&[2]), [(4, 0), (5, 1)], "only the second act");
        assert_eq!(positions(&[0, 2]), [(0, 0), (1, 1), (4, 0), (5, 1)]);
        assert_eq!(positions(&[]), []);
        let all: Vec<usize> = nav_rows(&outline, &points, false, |_| false).iter().map(|r| r.position).collect();
        assert_eq!(all, [0, 1, 2, 3, 4, 5], "without a search every item is a row");
    }
}
