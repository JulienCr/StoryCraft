//! The diff of a proposal, drawn in the page under the line it concerns, and the pieces the Inspector shares:
//! the struck old text, the inserted new text, the explanation as plain text and the buttons.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Id, Rect, RichText, Stroke, Ui, UiBuilder, pos2};
use scriptcraft_layout::Layout;

use super::proposals::{Kind, Proposal, Standing, block_text};
use super::{Act, Entry};
use crate::ScriptApp;
use crate::i18n::Language;
use crate::theme::Tokens;

/// Characters of the line kept on each side of the change.
const CONTEXT: usize = 36;

fn removed_colours(t: &Tokens) -> (Color32, Color32) {
    if t.dark {
        (Color32::from_rgb(0x5a, 0x24, 0x2a), Color32::from_rgb(0xff, 0xb4, 0xb4))
    } else {
        (Color32::from_rgb(0xfb, 0xdd, 0xdd), Color32::from_rgb(0xa8, 0x1e, 0x1e))
    }
}

fn added_colours(t: &Tokens) -> (Color32, Color32) {
    if t.dark {
        (Color32::from_rgb(0x1f, 0x4a, 0x31), Color32::from_rgb(0xa8, 0xf0, 0xc0))
    } else {
        (Color32::from_rgb(0xd7, 0xf3, 0xdf), Color32::from_rgb(0x17, 0x6b, 0x3a))
    }
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n { s.to_string() } else { format!("…{}", s.chars().skip(count - n).collect::<String>()) }
}

fn head(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

/// The unchanged words around the change, the old text struck on a red ground, the new text on a green one.
pub fn diff_job(t: &Tokens, before: &str, removed: &str, added: &str, after: &str) -> LayoutJob {
    let font = FontId::new(13.0, FontFamily::Name("courier".into()));
    let plain = TextFormat { font_id: font.clone(), color: t.text, ..Default::default() };
    let (rbg, rfg) = removed_colours(t);
    let (abg, afg) = added_colours(t);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.append(&tail(before, CONTEXT), 0.0, plain.clone());
    job.append(
        removed,
        0.0,
        TextFormat { font_id: font.clone(), color: rfg, background: rbg, strikethrough: Stroke::new(1.2, rfg), ..Default::default() },
    );
    job.append(" ", 0.0, plain.clone());
    job.append(added, 0.0, TextFormat { font_id: font, color: afg, background: abg, ..Default::default() });
    job.append(&head(after, CONTEXT), 0.0, plain);
    job
}

/// The diff of an entry against the live block, wrapped to the width of `ui`.
pub fn diff_of(ui: &Ui, t: &Tokens, e: &Entry, script: &scriptcraft_doc::Script) -> LayoutJob {
    let text = block_text(script, &e.proposal.row.block_id).unwrap_or_default();
    let (a, b) = (e.anchor.start.min(text.len()), e.anchor.end.min(text.len()));
    let (before, after) = (text.get(..a).unwrap_or_default(), text.get(b..).unwrap_or_default());
    let mut job = diff_job(t, before, &e.proposal.row.expected, &e.proposal.row.replacement, after);
    job.wrap.max_width = ui.available_width();
    job
}

/// The buttons of a pending rewrite: Accept, Refuse and, when there are siblings, Next variant.
pub fn buttons(ui: &mut Ui, t: &Tokens, lang: Language, id: &str, group: &str, siblings: usize, rebased: bool) -> Option<Act> {
    let mut act = None;
    ui.horizontal_wrapped(|ui| {
        let accept =
            egui::Button::new(RichText::new(lang.text(if rebased { "Accept rebased" } else { "Accept" })).color(Color32::WHITE)).fill(t.accent_fill);
        if ui.add(accept).clicked() {
            act = Some(Act::Accept(id.to_string()));
        }
        if ui.button(lang.text("Refuse")).clicked() {
            act = Some(Act::Refuse(id.to_string()));
        }
        if siblings > 1 && ui.button(lang.text("Next variant")).clicked() {
            act = Some(Act::Next(group.to_string()));
        }
    });
    act
}

/// The explanation: plain text only, never a link or an image (ADR-005 decision 10).
pub fn rationale(ui: &mut Ui, t: &Tokens, lang: Language, p: &Proposal) {
    let statement = match p.row.statement.as_str() {
        "fact" => "Fact",
        "suggestion" => "Suggestion",
        "hypothesis" => "Hypothesis",
        "appreciation" => "Appreciation",
        _ => "Uncertainty",
    };
    ui.label(RichText::new(lang.text(statement)).size(11.0).strong().color(t.text_soft));
    ui.add(egui::Label::new(RichText::new(&p.row.rationale).size(12.0).color(t.text)).wrap());
}

fn banner(ui: &mut Ui, t: &Tokens, lang: Language) {
    ui.label(RichText::new(lang.text("No change is applied to the text until you accept.")).size(11.0).color(t.accent));
}

/// Pending rewrites, grouped by variant siblings: `(group, entries of the group)` in the order of the view.
pub fn groups(entries: &[Entry]) -> Vec<(String, Vec<&Entry>)> {
    let mut out: Vec<(String, Vec<&Entry>)> = Vec::new();
    for e in entries.iter().filter(|e| e.standing == Standing::Pending && e.proposal.row.kind == Kind::Rewrite) {
        let g = e.proposal.group();
        match out.iter_mut().find(|(k, _)| *k == g) {
            Some((_, v)) => v.push(e),
            None => out.push((g, vec![e])),
        }
    }
    out
}

/// The entry a group shows now, and its rank among its siblings.
pub fn shown<'a>(app: &ScriptApp, group: &str, members: &[&'a Entry]) -> (usize, &'a Entry) {
    let rank = app.ai.shown.get(group).copied().unwrap_or(0) % members.len().max(1);
    (rank, members[rank])
}

/// Draws a card under the last line of every proposal's paragraph, inside the scroll area of the page. The card
/// lies over the paper: it can be collapsed to a tab so it never hides text for good.
pub fn paint_cards(app: &mut ScriptApp, ui: &mut Ui, layout: &Layout, rects: &[Rect]) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let clip = ui.clip_rect();
    let mut acts = Vec::new();
    let all = app.ai.view.clone();
    for (group, members) in groups(&all) {
        let (rank, e) = shown(app, &group, &members);
        let Ok(block) = e.proposal.row.block_id.parse::<scriptcraft_doc::BlockId>() else { continue };
        let Some(para) = app.session.resolve(block).map(|p| p.para) else { continue };
        let Some((page, y)) = layout
            .pages
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.lines.iter().map(move |l| (i, l)))
            .filter(|(_, l)| l.para == Some(para))
            .map(|(i, l)| (i, l.y + scriptcraft_geom::LINE_H))
            .next_back()
        else {
            continue;
        };
        let Some(pr) = rects.get(page) else { continue };
        let top = pr.top() + y * app.canvas.zoom + 4.0;
        let left = pr.left() + pr.width() * 0.1;
        let area = Rect::from_min_max(pos2(left, top), pos2(pr.right() - pr.width() * 0.06, top + 400.0));
        if !area.intersects(clip) {
            continue;
        }
        let collapsed = app.ai.collapsed.contains(&group);
        let id = Id::new(("ai-card", app.canvas.pane, &e.proposal.id));
        let mut child = ui.new_child(UiBuilder::new().max_rect(area).id_salt(id));
        child.set_clip_rect(clip);
        let frame = egui::Frame::NONE
            .fill(t.panel)
            .stroke(Stroke::new(1.5, t.accent))
            .corner_radius(crate::theme::RADIUS)
            .inner_margin(egui::Margin::same(8))
            .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(60) });
        frame.show(&mut child, |ui| {
            ui.set_width((area.width() - 18.0).max(120.0));
            let title = lang.format("AI proposal · variant {i} of {n}", &[("i", (rank + 1).to_string()), ("n", members.len().to_string())]);
            if collapsed {
                if ui.small_button(lang.text("Expand")).clicked() {
                    acts.push(Act::Collapse(group.clone()));
                }
                ui.label(RichText::new(title).size(12.0).color(t.text_soft));
                return;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(12.0).strong().color(t.accent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(lang.text("Collapse")).on_hover_text(lang.text("Hide this card; the proposal stays pending.")).clicked() {
                        acts.push(Act::Collapse(group.clone()));
                    }
                });
            });
            banner(ui, &t, lang);
            ui.add_space(2.0);
            let job = diff_of(ui, &t, e, &app.session.script);
            ui.label(job);
            ui.add_space(2.0);
            rationale(ui, &t, lang, &e.proposal);
            ui.add_space(4.0);
            if let Some(a) = buttons(ui, &t, lang, &e.proposal.id, &group, members.len(), e.anchor.rebased) {
                acts.push(a);
            }
        });
    }
    for a in acts {
        super::apply(app, a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_struck_text_and_the_inserted_text_are_set_apart() {
        let job = diff_job(&Tokens::get(false), "Il fait ", "chaud", "torride", ".");
        assert_eq!(job.text, "Il fait chaud torride.");
    }
}
