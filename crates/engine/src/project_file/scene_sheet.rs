//! The scene sheet (SC-014): what the author notes about a scene besides its synopsis. One row of
//! the author side table `scene_sheet` per scene, keyed by the scene id (the heading block id), so
//! the sheet follows its scene through moves, outside edits and reopening.
//!
//! The synopsis is not here: it stays the upstream `summary` of the heading, which `.fountain` keeps.

use std::collections::BTreeMap;

use scriptcraft_doc::BlockId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use storycraft_identity::SceneId;
use storycraft_project::{SideClass, SidePatch};

use super::{apply_group, refuse_in_collab};
use crate::{CmdError, CmdResult, Session, p};

/// Author side table of the scene sheets: the row id is the scene id.
pub const T_SCENE_SHEET: &str = "scene_sheet";

/// Longest text of a field, in characters.
const MAX_TEXT: usize = 4000;
/// Most characters added by hand to one scene.
const MAX_EXTRA_CHARACTERS: usize = 64;
const MAX_ID_LEN: usize = 128;
const PARAMS: [&str; 8] = ["scene", "status", "objective", "conflict", "stakes", "turning_point", "timeline", "extra_characters"];

/// The writing states of a scene, in the order a scene goes through them.
const SCENE_STATUSES: [&str; 4] = ["idea", "in_progress", "written", "to_rewrite"];

/// The row of one scene. Empty fields are not stored, and a sheet with nothing in it has no row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneSheet {
    /// One of [`SCENE_STATUSES`] as a string, or whatever a later version wrote, of any JSON type:
    /// kept as it is, so the row stays readable.
    #[serde(default, deserialize_with = "keep_value", skip_serializing_if = "Option::is_none")]
    pub status: Option<Value>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub objective: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub conflict: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stakes: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub turning_point: String,
    /// The story day, on the same axis as the bible's temporal windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<i64>,
    /// Bible character ids the author added to the cast the cues give.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_characters: Vec<String>,
    /// Fields a later version adds, carried through an edit untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn keep_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

impl SceneSheet {
    /// The status as text: the string stored, or the JSON of any other value; `None` when there is none.
    pub fn status_text(&self) -> Option<String> {
        match self.status.as_ref()? {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        }
    }

    /// The sheet a stored row holds, `None` when the row is not one.
    pub fn from_row(row: &Value) -> Option<SceneSheet> {
        serde_json::from_value(row.clone()).ok()
    }

    pub fn is_blank(&self) -> bool {
        *self == SceneSheet::default()
    }

    fn to_row(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// `text` as a field holds it: line breaks kept, other control characters dropped, trimmed.
fn clean_text(text: &str) -> String {
    let unified = text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let kept: String = unified.chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    kept.trim().to_string()
}

fn text_param(v: &Value, key: &str) -> Result<Option<String>, CmdError> {
    match v.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => {
            let text = clean_text(s);
            if text.chars().count() > MAX_TEXT {
                return Err(CmdError::Params(format!("`{key}` is longer than {MAX_TEXT} characters")));
            }
            Ok(Some(text))
        }
        Some(_) => Err(CmdError::Params(format!("`{key}` must be a string"))),
    }
}

fn timeline_param(v: &Value) -> Result<Option<Option<i64>>, CmdError> {
    match v.get("timeline") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(n) => n.as_i64().map(|d| Some(Some(d))).ok_or_else(|| CmdError::Params("`timeline` must be a whole number or null".into())),
    }
}

fn status_param(v: &Value) -> Result<Option<Option<String>>, CmdError> {
    match v.get("status") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(s)) if SCENE_STATUSES.contains(&s.as_str()) => Ok(Some(Some(s.clone()))),
        Some(_) => Err(CmdError::Params(format!("`status` must be null or one of {}", SCENE_STATUSES.join(", ")))),
    }
}

fn characters_param(v: &Value) -> Result<Option<Vec<String>>, CmdError> {
    let bad = || CmdError::Params(format!("`extra_characters` must be a list of at most {MAX_EXTRA_CHARACTERS} bible character ids"));
    let Some(list) = v.get("extra_characters") else { return Ok(None) };
    let items = list.as_array().filter(|a| a.len() <= MAX_EXTRA_CHARACTERS).ok_or_else(bad)?;
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let id = item.as_str().ok_or_else(bad)?;
        if id.is_empty() || id.len() > MAX_ID_LEN || id.chars().any(char::is_control) {
            return Err(bad());
        }
        if !out.iter().any(|known| known == id) {
            out.push(id.to_string());
        }
    }
    Ok(Some(out))
}

/// `scene.setSheet`: change some fields of one scene's sheet as one undo step. A field left out keeps
/// its value; a change that leaves the sheet as it was makes no step.
pub(crate) fn set_sheet(s: &mut Session, v: &Value) -> CmdResult {
    refuse_in_collab(s)?;
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    if let Some(key) = v.as_object().into_iter().flat_map(Map::keys).find(|k| !PARAMS.contains(&k.as_str())) {
        return Err(CmdError::Params(format!("unknown parameter `{key}`")));
    }
    let scene: BlockId = p::req_str(v, "scene")?.parse().map_err(|_| CmdError::Params("`scene` is not a scene id".into()))?;
    if !storycraft_identity::scene_exists(&s.script, SceneId(scene)) {
        return Err(CmdError::Params(format!("no scene has the id {scene}")));
    }
    if !matches!(link.with_project(|pr| pr.side_class(T_SCENE_SHEET)), Ok(Some(SideClass::Author))) {
        return Err(CmdError::Disabled("this project cannot keep scene sheets (it was opened read-only)".into()));
    }
    let row_id = scene.to_string();
    let stored = link.side_row(T_SCENE_SHEET, &row_id).map_err(CmdError::Failed)?;
    let current = match &stored {
        None => SceneSheet::default(),
        Some(row) => SceneSheet::from_row(row).ok_or_else(|| CmdError::Failed("the stored sheet of this scene cannot be read".into()))?,
    };
    let mut next = current.clone();
    if let Some(status) = status_param(v)? {
        next.status = status.map(Value::String);
    }
    if let Some(t) = text_param(v, "objective")? {
        next.objective = t;
    }
    if let Some(t) = text_param(v, "conflict")? {
        next.conflict = t;
    }
    if let Some(t) = text_param(v, "stakes")? {
        next.stakes = t;
    }
    if let Some(t) = text_param(v, "turning_point")? {
        next.turning_point = t;
    }
    if let Some(day) = timeline_param(v)? {
        next.timeline = day;
    }
    if let Some(ids) = characters_param(v)? {
        next.extra_characters = ids;
    }
    if next == current {
        return Ok(json!({"scene": row_id, "changed": false}));
    }
    let value = (!next.is_blank()).then(|| next.to_row());
    apply_group(s, &link, "Edit scene sheet", vec![SidePatch { table: T_SCENE_SHEET.into(), id: row_id.clone(), expect: stored, value }], &[])?;
    Ok(json!({"scene": row_id, "changed": true}))
}

impl Session {
    /// The scene sheets of the open project by scene id (`None` without a project), unsaved edits included.
    pub fn scene_sheets(&self) -> Option<Result<BTreeMap<String, SceneSheet>, String>> {
        let read = |rows: Vec<(String, Value)>| rows.into_iter().filter_map(|(id, v)| SceneSheet::from_row(&v).map(|sheet| (id, sheet))).collect();
        self.project.as_ref().map(|l| l.live_rows(T_SCENE_SHEET).map(read))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::path::{Path, PathBuf};

    use scriptcraft_doc::Script;
    use serde_json::{Value, json};

    use super::*;

    const TEXT: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nMARTA\nIs it morning?\n\nINT. GARDEN - DAY\n\nBirds.\n";

    fn run(s: &mut Session, id: &str, v: Value) -> Value {
        s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    fn new_session(dir: &Path) -> Session {
        let mut s = Session::new(Script::new());
        s.autosave_dir = Some(dir.join("data"));
        s
    }

    /// A project over `TEXT`; returns it with its root.
    fn project(dir: &Path) -> (Session, PathBuf) {
        let file = dir.join("night.fountain");
        std::fs::write(&file, TEXT).unwrap();
        let mut s = new_session(dir);
        run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
        let root = dir.join("Night.storycraft");
        run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
        (s, root)
    }

    fn scene_id(s: &Session, index: usize) -> String {
        let para = s.script.scenes()[index].para;
        s.scene_id_of(para).unwrap().to_string()
    }

    fn sheet(s: &Session, id: &str) -> SceneSheet {
        s.scene_sheets().unwrap().unwrap().get(id).cloned().unwrap_or_default()
    }

    fn set(s: &mut Session, id: &str, fields: Value) -> Value {
        let mut v = fields;
        v["scene"] = json!(id);
        run(s, "scene.setSheet", v)
    }

    #[test]
    fn each_field_is_one_undo_step_and_undo_and_redo_restore_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = project(dir.path());
        let id = scene_id(&s, 0);
        let fields = [
            ("objective", json!("Get the coffee")),
            ("conflict", json!("The pot is empty")),
            ("stakes", json!("Her job")),
            ("turning_point", json!("Marta gives up")),
            ("timeline", json!(3)),
            ("extra_characters", json!(["c-marta"])),
        ];
        for (name, value) in &fields {
            set(&mut s, &id, json!({ *name: value }));
        }
        let all = sheet(&s, &id);
        assert_eq!((all.objective.as_str(), all.timeline), ("Get the coffee", Some(3)));
        assert_eq!(all.extra_characters, ["c-marta"]);
        for (name, _) in fields.iter().rev() {
            assert!(s.undo(), "{name}");
            let now = serde_json::to_value(sheet(&s, &id)).unwrap();
            assert!(now.get(*name).is_none(), "one undo took {name} away and left the rest: {now}");
        }
        assert!(sheet(&s, &id).is_blank());
        assert!(s.redo());
        assert_eq!(sheet(&s, &id).objective, "Get the coffee");
    }

    #[test]
    fn a_change_that_changes_nothing_makes_no_step_and_a_blank_sheet_has_no_row() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = project(dir.path());
        let id = scene_id(&s, 0);
        let first = set(&mut s, &id, json!({"objective": "  Get the coffee \r\n"}));
        assert_eq!(first["changed"], true);
        let label = s.undo_label();
        let again = set(&mut s, &id, json!({"objective": "Get the coffee"}));
        assert_eq!(again["changed"], false);
        assert_eq!(s.undo_label(), label, "no step was pushed");
        set(&mut s, &id, json!({"objective": ""}));
        let link = s.project.clone().unwrap();
        assert_eq!(link.side_row(T_SCENE_SHEET, &id).unwrap(), None, "an emptied sheet leaves no row");
    }

    #[test]
    fn a_field_left_out_keeps_its_value_and_bad_parameters_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = project(dir.path());
        let id = scene_id(&s, 0);
        set(&mut s, &id, json!({"objective": "Get the coffee", "timeline": 2}));
        set(&mut s, &id, json!({"conflict": "Empty pot"}));
        let kept = sheet(&s, &id);
        assert_eq!((kept.objective.as_str(), kept.conflict.as_str(), kept.timeline), ("Get the coffee", "Empty pot", Some(2)));
        set(&mut s, &id, json!({"timeline": null}));
        assert_eq!(sheet(&s, &id).timeline, None);

        let label = s.undo_label();
        for bad in [
            json!({"scene": id, "objective": 3}),
            json!({"scene": id, "timeline": "soon"}),
            json!({"scene": id, "timeline": 1.5}),
            json!({"scene": id, "extra_characters": "c-marta"}),
            json!({"scene": id, "extra_characters": [""]}),
            json!({"scene": id, "summary": "not a sheet field"}),
            json!({"scene": "not-an-id", "objective": "x"}),
            json!({"scene": "00000000-0000-7000-8000-000000000000", "objective": "x"}),
            json!({"objective": "x"}),
        ] {
            assert!(s.run("scene.setSheet", &bad).is_err(), "{bad}");
        }
        assert_eq!(s.undo_label(), label);
        assert_eq!(sheet(&s, &id).objective, "Get the coffee");
    }

    #[test]
    fn a_text_over_the_limit_is_refused_whole_and_never_cut() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = project(dir.path());
        let id = scene_id(&s, 0);
        let exact = "a".repeat(MAX_TEXT);
        set(&mut s, &id, json!({"objective": format!("  {exact}\n ")}));
        assert_eq!(sheet(&s, &id).objective, exact, "the limit itself is allowed");
        let label = s.undo_label();
        let too_long = format!("{exact}b");
        assert!(s.run("scene.setSheet", &json!({"scene": id, "objective": too_long})).is_err());
        assert_eq!((sheet(&s, &id).objective, s.undo_label()), (exact, label), "nothing was cut and stored");
    }

    #[test]
    fn only_a_scene_heading_can_carry_a_sheet_and_a_plain_script_has_none() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = project(dir.path());
        let action = s.script.paras.iter().find(|p| p.element == scriptcraft_doc::Element::Action).and_then(|p| p.id).unwrap();
        let err = s.run("scene.setSheet", &json!({"scene": action.to_string(), "objective": "x"})).unwrap_err();
        assert!(matches!(err, CmdError::Params(_)), "{err}");

        let mut plain = Session::new(Script::new());
        let err = plain.run("scene.setSheet", &json!({"scene": "00000000-0000-7000-8000-000000000000", "objective": "x"})).unwrap_err();
        assert!(matches!(err, CmdError::Disabled(_)), "{err}");
        assert!(plain.scene_sheets().is_none());
    }

    #[test]
    fn the_command_is_for_the_person_at_the_keyboard() {
        assert!(crate::cmd::is_human_only("scene.setSheet"));
        let listed = crate::cmd::registry().describe(None);
        let entry = listed.as_array().unwrap().iter().find(|c| c["id"] == "scene.setSheet").unwrap();
        assert_eq!(entry["humanOnly"], true);
    }

    #[test]
    fn the_sheet_survives_a_save_and_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, root) = project(dir.path());
        let id = scene_id(&s, 1);
        set(
            &mut s,
            &id,
            json!({"objective": "Find the birds", "turning_point": "They are gone", "timeline": 7, "extra_characters": ["c-a", "c-b", "c-a"]}),
        );
        assert!(s.dirty, "the edit asks to be saved");
        run(&mut s, "file.save", json!({}));
        run(&mut s, "project.close", json!({}));

        let mut again = new_session(dir.path());
        run(&mut again, "file.open", json!({"path": root.to_str().unwrap()}));
        assert_eq!(scene_id(&again, 1), id, "the scene kept its id");
        let back = sheet(&again, &id);
        assert_eq!((back.objective.as_str(), back.turning_point.as_str(), back.timeline), ("Find the birds", "They are gone", Some(7)));
        assert_eq!(back.extra_characters, ["c-a", "c-b"], "the duplicate went");
        assert!(sheet(&again, &scene_id(&again, 0)).is_blank(), "the other scene has no sheet");
    }

    /// The discriminating test: a row keyed by paragraph or scene index would stay at index 1 while
    /// its scene moves to index 2.
    #[test]
    fn the_sheet_stays_with_its_scene_when_an_outside_edit_inserts_a_scene_before_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, root) = project(dir.path());
        let id = scene_id(&s, 1);
        set(&mut s, &id, json!({"objective": "Find the birds"}));
        run(&mut s, "file.save", json!({}));
        run(&mut s, "project.close", json!({}));

        let path = root.join("scripts/night.fountain");
        let before = std::fs::read_to_string(&path).unwrap();
        let after = before.replacen("INT. KITCHEN - NIGHT", "INT. CELLAR - DAY\n\nDust.\n\nINT. KITCHEN - NIGHT", 1);
        assert_ne!(before, after);
        std::fs::write(&path, after).unwrap();

        let mut again = new_session(dir.path());
        run(&mut again, "file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true}));
        let headings: Vec<String> = again.script.scenes().iter().map(|sc| sc.heading.clone()).collect();
        assert_eq!(headings, ["INT. CELLAR - DAY", "INT. KITCHEN - NIGHT", "INT. GARDEN - DAY"]);
        assert_eq!(scene_id(&again, 2), id, "the garden kept its id");
        assert_eq!(sheet(&again, &scene_id(&again, 2)).objective, "Find the birds");
        assert!(sheet(&again, &scene_id(&again, 1)).is_blank(), "the scene now at the old index has no sheet");
        assert!(sheet(&again, &scene_id(&again, 0)).is_blank());
    }

    fn stored(s: &Session, id: &str) -> Value {
        s.project.clone().unwrap().side_row(T_SCENE_SHEET, id).unwrap().unwrap_or(Value::Null)
    }

    #[test]
    fn the_status_takes_four_values_clears_with_null_and_refuses_the_rest_without_a_step() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = project(dir.path());
        let id = scene_id(&s, 0);
        let start = s.undo_depth();
        for (k, value) in ["idea", "in_progress", "written", "to_rewrite"].iter().enumerate() {
            let done = set(&mut s, &id, json!({ "status": value }));
            assert_eq!(done["changed"], true, "{value}");
            assert_eq!(stored(&s, &id)["status"], *value);
            assert_eq!(s.undo_depth(), start + k + 1, "one step each");
        }
        assert_eq!(set(&mut s, &id, json!({"status": "to_rewrite"}))["changed"], false, "the same status makes no step");
        assert_eq!(s.undo_depth(), start + 4);
        for bad in [json!("done"), json!(""), json!(2), json!("Written")] {
            assert!(s.run("scene.setSheet", &json!({"scene": id, "status": bad})).is_err(), "{bad}");
        }
        assert_eq!((stored(&s, &id)["status"].clone(), s.undo_depth()), (json!("to_rewrite"), start + 4));
        set(&mut s, &id, json!({"status": null}));
        assert_eq!(stored(&s, &id), Value::Null, "a sheet with nothing left has no row");
        assert!(s.undo());
        assert_eq!(stored(&s, &id)["status"], "to_rewrite");
    }

    /// A later version may know more statuses, or store them another way: whatever JSON is there must stay
    /// readable and editable, and come back from any other edit, a save and a reopen as it was.
    #[test]
    fn a_status_this_version_does_not_know_survives_an_edit_a_save_and_a_reopen() {
        for (k, unknown) in [json!("archived"), json!(3), json!({"x": 1}), json!([true]), json!(null)].into_iter().enumerate() {
            let dir = tempfile::tempdir().unwrap();
            let (mut s, root) = project(dir.path());
            let id = scene_id(&s, 1);
            let row = json!({"status": unknown, "objective": "Find the birds", "next_version_key": [1, 2]});
            run(&mut s, "project.applyPatches", json!({"patches": [{"table": T_SCENE_SHEET, "id": id, "expect": null, "value": row}]}));
            let read = s.scene_sheets().unwrap().unwrap();
            assert_eq!(read.get(&id).map(|sh| sh.objective.as_str()), Some("Find the birds"), "case {k}: the row is still read");
            assert_eq!(stored(&s, &id)["status"], unknown, "case {k}");

            set(&mut s, &id, json!({"conflict": "Rain"}));
            let after = stored(&s, &id);
            assert_eq!((after["status"].clone(), after["next_version_key"].clone()), (unknown.clone(), json!([1, 2])), "case {k}: {after}");
            run(&mut s, "file.save", json!({}));
            run(&mut s, "project.close", json!({}));

            let mut again = new_session(dir.path());
            run(&mut again, "file.open", json!({"path": root.to_str().unwrap()}));
            let second = scene_id(&again, 1);
            let back = stored(&again, &second);
            assert_eq!((back["status"].clone(), back["conflict"].as_str()), (unknown.clone(), Some("Rain")), "case {k}: {back}");
            assert_eq!(back["next_version_key"], json!([1, 2]));

            // A command may only write a known status, and replaces the unknown one.
            let refused = again.run("scene.setSheet", &json!({"scene": second, "status": unknown})).is_err();
            assert_eq!(refused, !unknown.is_null(), "case {k}");
            set(&mut again, &second, json!({"status": "written"}));
            assert_eq!(stored(&again, &second)["status"], "written", "case {k}");
        }
    }

    #[test]
    fn a_status_moves_with_its_scene_and_not_with_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, root) = project(dir.path());
        let id = scene_id(&s, 0);
        set(&mut s, &id, json!({"status": "written"}));
        run(&mut s, "scene.move", json!({"from": 0, "to": 1}));
        run(&mut s, "file.save", json!({}));
        run(&mut s, "project.close", json!({}));
        let mut again = new_session(dir.path());
        run(&mut again, "file.open", json!({"path": root.to_str().unwrap()}));
        assert_eq!(scene_id(&again, 1), id);
        assert_eq!(stored(&again, &id)["status"], "written");
        assert!(sheet(&again, &scene_id(&again, 0)).is_blank());
    }

    /// A project whose garden scene carries a sheet, closed, then rewritten so the garden heading is ambiguous.
    fn sheet_on_an_ambiguous_scene(dir: &Path) -> (Session, String) {
        let (mut s, root) = project(dir);
        let id = scene_id(&s, 1);
        set(&mut s, &id, json!({"objective": "Find the birds"}));
        run(&mut s, "file.save", json!({}));
        run(&mut s, "project.close", json!({}));
        let path = root.join("scripts/night.fountain");
        let before = std::fs::read_to_string(&path).unwrap();
        let twins = "INT. GARDEN - DAY - LATER

Birds.

INT. GARDEN - DAY

Birds.";
        let after = before.replacen(
            "INT. GARDEN - DAY

Birds.",
            twins,
            1,
        );
        assert_ne!(before, after);
        std::fs::write(&path, after).unwrap();
        let mut again = new_session(dir);
        run(&mut again, "file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true}));
        (again, id)
    }

    /// The heading ambiguity of `id` in a review, with the id of its first candidate.
    fn heading_item(review: &Value, id: &str) -> (Value, String) {
        let item = review["pending"].as_array().unwrap().iter().find(|i| i["old"] == id).unwrap_or_else(|| panic!("not listed: {review}")).clone();
        let candidate = item["candidates"][0]["id"].as_str().unwrap().to_string();
        (item, candidate)
    }

    /// The scene id is the row key, which the link scan once ignored: the sheet was orphaned without a word.
    #[test]
    fn a_sheet_on_an_ambiguous_scene_is_listed_for_review_and_follows_a_confirmed_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, id) = sheet_on_an_ambiguous_scene(dir.path());
        assert!(s.script.scenes().iter().all(|sc| s.scene_id_of(sc.para).unwrap().to_string() != id), "no scene took the old id");
        let (item, candidate) = heading_item(&run(&mut s, "project.identityReview", json!({})), &id);
        assert_eq!((item["links"][0]["table"].as_str(), item["links"][0]["row"].as_str()), (Some("scene_sheet"), Some(id.as_str())));

        run(&mut s, "project.confirmBlock", json!({"old": id, "same": true, "candidate": candidate}));
        let heading = s.script.scenes().iter().find(|sc| s.scene_id_of(sc.para).unwrap().to_string() == id).map(|sc| sc.heading.clone());
        assert_eq!(heading.as_deref(), Some("INT. GARDEN - DAY - LATER"), "the confirmed candidate took the old id");
        assert_eq!(sheet(&s, &id).objective, "Find the birds");
    }

    #[test]
    fn a_sheet_whose_scene_is_answered_as_new_is_listed_as_a_link_without_a_block() {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, id) = sheet_on_an_ambiguous_scene(dir.path());
        let (_, candidate) = heading_item(&run(&mut s, "project.identityReview", json!({})), &id);
        run(&mut s, "project.confirmBlock", json!({"old": id, "same": false, "candidate": candidate}));
        let r = run(&mut s, "project.identityReview", json!({}));
        let gone = r["dangling"].as_array().unwrap().iter().find(|g| g["old"] == id.as_str()).unwrap_or_else(|| panic!("not listed: {r}"));
        assert_eq!(gone["links"][0]["table"], "scene_sheet");
    }
}
