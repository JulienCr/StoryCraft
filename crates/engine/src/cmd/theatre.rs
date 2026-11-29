//! The French theatre profile: the speech layout of the open play, its cast list and the roles an
//! actor's script can highlight. Turning the profile on or off is `template.apply` with
//! `theatre-fr`.

use std::collections::HashSet;

use scriptcraft_doc::{TheatreStyle, character_name};
use scriptcraft_layout::CastEntry;
use serde_json::{Value, json};

use crate::{CmdError, CmdResult, CommandSpec, Session, p};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("theatre.get", "Theatre Profile", "Document › Speech Layout", get).pure(),
        CommandSpec::new("theatre.setStyle", "Set Speech Layout", "Document › Speech Layout", set_style)
            .params(r#"{"style": "centered"|"inline"|"stacked"} (a theatre document only: apply the `theatre-fr` template first)"#)
            .when(is_theatre),
        CommandSpec::new("theatre.cast", "Cast List", "Document › Speech Layout", cast)
            .params(r#"→ {"cast": [{"name", "description"}], "bible": bool} (the cast page's roles, in order of first cue)"#)
            .pure(),
    ]
}

fn is_theatre(s: &Session) -> Option<&'static str> {
    s.script.settings.theatre.is_none().then_some("this is not a theatre document: apply the French Theatre template first")
}

fn styles_json() -> Value {
    Value::Array(TheatreStyle::ALL.into_iter().map(|t| json!({"id": t.id(), "name": t.name()})).collect())
}

fn get(s: &mut Session, _: &Value) -> CmdResult {
    let style = s.script.settings.theatre;
    Ok(json!({"profile": style.is_some(), "style": style.map(TheatreStyle::id), "styles": styles_json()}))
}

fn set_style(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "style")?;
    let style = TheatreStyle::parse(name).ok_or_else(|| {
        let ids: Vec<&str> = TheatreStyle::ALL.iter().map(|t| t.id()).collect();
        CmdError::Params(format!("unknown speech layout `{name}` ({})", ids.join(", ")))
    })?;
    if s.script.settings.theatre.is_none() {
        return Err(CmdError::Disabled("this is not a theatre document: apply the `theatre-fr` template first".into()));
    }
    s.script.settings.set_theatre_style(style);
    s.invalidate();
    Ok(json!({"style": style.id(), "pages": s.layout().script_pages()}))
}

/// A role of the cast page and, when the bible knows the character, its canon status (`canonical`, `hypothesis`...).
pub struct CastRole {
    pub entry: CastEntry,
    pub canon: Option<&'static str>,
}

/// The roles of the cast page: each speaking character once, in order of first cue. With a
/// project the bible's reference name and description stand in for the cue.
pub fn cast_roles(s: &Session) -> (Vec<CastRole>, bool) {
    let cues = s.script.characters();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(Ok(bible)) = s.bible() {
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for cue in &cues {
            match bible.resolve_name(cue) {
                Some(c) if seen.insert(c.id.clone()) => {
                    let entry = CastEntry { name: c.name.to_uppercase(), description: c.description.trim().to_string() };
                    out.push(CastRole { entry, canon: Some(canon_id(c.standing.status)) });
                }
                Some(_) => {}
                None => out.push(CastRole { entry: CastEntry { name: cue.clone(), description: String::new() }, canon: None }),
            }
        }
        return (out, true);
    }
    (cues.into_iter().map(|name| CastRole { entry: CastEntry { name, description: String::new() }, canon: None }).collect(), false)
}

#[cfg(not(target_arch = "wasm32"))]
fn canon_id(c: storycraft_bible::CanonStatus) -> &'static str {
    use storycraft_bible::CanonStatus;
    match c {
        CanonStatus::Canonical => "canonical",
        CanonStatus::Hypothesis => "hypothesis",
        CanonStatus::ToVerify => "toVerify",
        CanonStatus::AiProposal => "aiProposal",
        CanonStatus::Obsolete => "obsolete",
    }
}

/// [`cast_roles`] without the standing: what the cast page prints.
pub fn cast_entries(s: &Session) -> (Vec<CastEntry>, bool) {
    let (roles, bible) = cast_roles(s);
    (roles.into_iter().map(|r| r.entry).collect(), bible)
}

/// What a PDF of the open script adds: the cast pages when `cast` and the script is a play, and
/// the highlight of `role`. Every PDF the session writes takes its cast from here.
pub fn extras(s: &Session, cast: bool, role: Option<&str>) -> scriptcraft_pdf::Extras {
    let cast = if cast && s.script.settings.theatre.is_some() { scriptcraft_layout::cast_pages(&s.script, &cast_entries(s).0) } else { Vec::new() };
    scriptcraft_pdf::Extras { cast, highlight: role.map(|r| role_keys(s, r)).unwrap_or_default() }
}

/// The pages and extras of the PDF the session writes for the whole script.
pub struct PdfJob {
    pub layout: std::sync::Arc<scriptcraft_layout::Layout>,
    pub pages: Vec<usize>,
    pub extras: scriptcraft_pdf::Extras,
}

/// The whole script as a PDF job: every laid-out page, with the cast pages of a play.
pub fn pdf_job(s: &mut Session) -> PdfJob {
    let layout = s.layout();
    let pages = (0..layout.pages.len()).collect();
    PdfJob { layout, pages, extras: extras(s, true, None) }
}

/// The whole script as a PDF, with the cast pages of a play (bible names and descriptions included).
pub fn pdf_bytes(s: &mut Session) -> Result<Vec<u8>, String> {
    let job = pdf_job(s);
    scriptcraft_pdf::export_pages_with(&s.script, &job.layout, &job.pages, &job.extras).map_err(|e| e.to_string())
}

fn cast(s: &mut Session, _: &Value) -> CmdResult {
    let (entries, bible) = cast_entries(s);
    Ok(json!({"cast": entries, "bible": bible}))
}

/// The names an actor's script highlights for `role`: the name itself, and with a project every
/// name and alias of the same character.
pub fn role_keys(s: &Session, role: &str) -> HashSet<String> {
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut keys: HashSet<String> = HashSet::from([scriptcraft_pdf::role_key(role)]);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(Ok(bible)) = s.bible()
        && let Some(target) = bible.resolve_name(&character_name(role))
    {
        keys.insert(scriptcraft_pdf::role_key(&target.name));
        keys.extend(target.aliases.iter().map(|a| scriptcraft_pdf::role_key(a)));
        keys.extend(
            s.script.characters().iter().filter(|c| bible.resolve_name(c).is_some_and(|x| x.id == target.id)).map(|c| scriptcraft_pdf::role_key(c)),
        );
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (s, character_name);
    keys
}
