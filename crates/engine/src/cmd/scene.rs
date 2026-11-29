//! Scenes: navigator list, go to, index-card summaries, reordering, scene numbers.

use scriptcraft_doc::{Element, Pos};
use serde_json::{Value, json};

use super::set_caret;
use crate::{CmdError, CmdResult, CommandSpec, Session, p};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("scene.list", "Scenes", "View › Navigator", list).pure(),
        CommandSpec::new("scene.goto", "Go to Scene", "View › Navigator", goto).params(r#"{"index": n (0-based)}"#).pure(),
        CommandSpec::new("scene.setSummary", "Edit Index Card Summary", "View › Index Cards", set_summary)
            .params(r#"{"index": n, "summary": string}"#),
        CommandSpec::new("scene.setHeading", "Edit Scene Heading", "View › Index Cards", set_heading).params(r#"{"index": n, "heading": string}"#),
        CommandSpec::new("scene.move", "Move Scene", "View › Index Cards", move_scene)
            .params(r#"{"from": n, "to": n, "scene": SceneId (optional guard: refused unless it is the scene at `from`)}"#),
        CommandSpec::new("scene.moveUp", "Move Scene Up", "Document", move_up).when(cannot_move_up),
        CommandSpec::new("scene.moveDown", "Move Scene Down", "Document", move_down).when(cannot_move_down),
        CommandSpec::new("scene.setColor", "Card Colour", "View › Index Cards", set_color)
            .params(r#"{"index": n, "color": "red"|"orange"|"yellow"|"green"|"teal"|"blue"|"purple"|"pink"|null}"#),
        CommandSpec::new("scene.setTags", "Card Tags", "View › Index Cards", set_tags)
            .params(r#"{"index": n, "tags": [string] or "comma, separated"}"#),
        CommandSpec::new("scene.numberAll", "Number Scenes", "Production › Scene Numbers", number_all).when(unlocked),
        CommandSpec::new("scene.clearNumbers", "Remove Scene Numbers", "Production › Scene Numbers", clear_numbers).when(unlocked),
        CommandSpec::new("scene.setNumber", "Set Scene Number", "Production › Scene Numbers", set_number).params(r#"{"index": n, "number": string}"#),
    ]
}

/// Renumbering and removing numbers wait until scene numbers are unlocked.
fn unlocked(s: &Session) -> Option<&'static str> {
    s.script.settings.scene_numbers_locked.then_some("scene numbers are locked")
}

fn list(s: &mut Session, _: &Value) -> CmdResult {
    let l = s.layout();
    let cur = s.script.scene_of(s.sel.focus.para);
    Ok(json!({
        "current": cur,
        "scenes": s.script.scenes().iter().map(|sc| json!({
            "index": sc.index, "para": sc.para, "heading": sc.heading, "number": sc.number,
            "summary": sc.summary, "page": l.page_number_of(sc.para), "pageLabel": l.page_label_of(sc.para),
            "color": sc.color.map(|c| c.id()), "tags": sc.tags,
        })).collect::<Vec<_>>(),
    }))
}

fn scene_para(s: &Session, v: &Value) -> Result<usize, CmdError> {
    let i = p::req_usize(v, "index")?;
    s.script.scenes().get(i).map(|sc| sc.para).ok_or_else(|| CmdError::Params(format!("no scene {i}")))
}

fn goto(s: &mut Session, v: &Value) -> CmdResult {
    let para = scene_para(s, v)?;
    set_caret(s, Pos::new(para, 0));
    super::sel_result(s)
}

fn set_summary(s: &mut Session, v: &Value) -> CmdResult {
    let para = scene_para(s, v)?;
    let text = p::req_str(v, "summary")?;
    s.script.para_mut(para)?.summary = scriptcraft_doc::sanitize(text);
    Ok(json!({"para": para}))
}

fn set_heading(s: &mut Session, v: &Value) -> CmdResult {
    let para = scene_para(s, v)?;
    let text = p::req_str(v, "heading")?;
    s.script.para_mut(para)?.text = scriptcraft_doc::sanitize(text).to_uppercase();
    Ok(json!({"para": para}))
}

/// Refuses a move whose optional `scene` guard (a scene id) is not the scene at `para`: the
/// caller's index went stale. `para` is `None` when the index names no scene.
pub(super) fn check_scene_guard(s: &Session, v: &Value, para: Option<usize>) -> Result<(), CmdError> {
    let guard = match v.get("scene") {
        None | Some(Value::Null) => return Ok(()),
        Some(Value::String(g)) => g,
        Some(_) => return Err(CmdError::Params("`scene` must be a scene id".into())),
    };
    match para.and_then(|p| s.scene_id_of(p)) {
        Some(id) if id.to_string() == *guard => Ok(()),
        _ => Err(CmdError::Params(format!("scene `{guard}` is not at that place any more: nothing was moved"))),
    }
}

fn move_scene(s: &mut Session, v: &Value) -> CmdResult {
    let from = p::req_usize(v, "from")?;
    let to = p::req_usize(v, "to")?;
    check_scene_guard(s, v, s.script.scenes().get(from).map(|sc| sc.para))?;
    relocate(s, from, to)
}

fn relocate(s: &mut Session, from: usize, to: usize) -> CmdResult {
    let para = s.script.move_scene(from, to)?;
    set_caret(s, Pos::new(para, 0));
    Ok(json!({"para": para}))
}

/// The scene under the caret and how many scenes there are.
fn caret_scene(s: &Session) -> Option<(usize, usize)> {
    s.script.scene_of(s.sel.focus.para).map(|i| (i, s.script.scenes().len()))
}

fn cannot_move_up(s: &Session) -> Option<&'static str> {
    match caret_scene(s) {
        None => Some("the caret is not in a scene"),
        Some((0, _)) => Some("the scene is already the first"),
        Some(_) => None,
    }
}

fn cannot_move_down(s: &Session) -> Option<&'static str> {
    match caret_scene(s) {
        None => Some("the caret is not in a scene"),
        Some((i, n)) if i + 1 >= n => Some("the scene is already the last"),
        Some(_) => None,
    }
}

fn move_up(s: &mut Session, _: &Value) -> CmdResult {
    let (i, _) = caret_scene(s).ok_or_else(|| CmdError::Failed("the caret is not in a scene".into()))?;
    let to = i.checked_sub(1).ok_or_else(|| CmdError::Failed("the scene is already the first".into()))?;
    relocate(s, i, to)
}

fn move_down(s: &mut Session, _: &Value) -> CmdResult {
    let (i, n) = caret_scene(s).ok_or_else(|| CmdError::Failed("the caret is not in a scene".into()))?;
    if i + 1 >= n {
        return Err(CmdError::Failed("the scene is already the last".into()));
    }
    relocate(s, i, i + 1)
}

fn number_all(s: &mut Session, _: &Value) -> CmdResult {
    s.script.number_scenes();
    s.script.settings.show_scene_numbers = true;
    Ok(json!({"scenes": s.script.scenes().len()}))
}

fn clear_numbers(s: &mut Session, _: &Value) -> CmdResult {
    for p in &mut s.script.paras {
        p.scene_number = None;
    }
    Ok(json!({}))
}

fn set_number(s: &mut Session, v: &Value) -> CmdResult {
    let para = scene_para(s, v)?;
    let n = scriptcraft_doc::sanitize(p::req_str(v, "number")?).trim().chars().take(8).collect::<String>();
    let p = s.script.para_mut(para)?;
    if p.element == Element::SceneHeading {
        p.scene_number = (!n.is_empty()).then_some(n);
    }
    Ok(json!({"para": para}))
}

fn set_color(s: &mut Session, v: &Value) -> CmdResult {
    let para = scene_para(s, v)?;
    let color = match v.get("color") {
        None | Some(Value::Null) => None,
        Some(Value::String(c)) if c.is_empty() || c == "none" => None,
        Some(Value::String(c)) => Some(scriptcraft_doc::CardColor::parse(c).ok_or_else(|| CmdError::Params(format!("unknown colour `{c}`")))?),
        Some(_) => return Err(CmdError::Params("`color` must be a colour name or null".into())),
    };
    s.script.para_mut(para)?.color = color;
    Ok(json!({"para": para, "color": color.map(|c| c.id())}))
}

fn set_tags(s: &mut Session, v: &Value) -> CmdResult {
    let para = scene_para(s, v)?;
    let tags: Vec<String> = match v.get("tags") {
        Some(Value::String(t)) => scriptcraft_doc::clean_tags(t.split(',')),
        Some(Value::Array(a)) => scriptcraft_doc::clean_tags(a.iter().filter_map(Value::as_str)),
        None | Some(Value::Null) => Vec::new(),
        Some(_) => return Err(CmdError::Params("`tags` must be a list or a comma-separated string".into())),
    };
    s.script.para_mut(para)?.tags = tags.clone();
    Ok(json!({"para": para, "tags": tags}))
}
