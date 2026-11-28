//! What the theatre views show, read off the script: the acts and scenes, the roles, and who speaks
//! in which scene (SC-012c). Read-only: nothing here is stored or journaled.
//!
//! A role is a speaker named by a cue, with `(V.O.)`-style extensions dropped. Presence is a cue in
//! the scene; silent presence in a stage direction is not detected.

use scriptcraft_doc::{Element, Script, StructureKind, character_name, voices::character_key};
use unicode_normalization::UnicodeNormalization;

/// The role a cue belongs to when the story bible knows it: its identity and the name to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    pub name: String,
}

/// A speaking role, in order of first cue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    /// Stable between derivations of the same text: `bible:<id>` or `cue:<normalized name>`.
    pub key: String,
    pub name: String,
    /// Cues in the whole script, scene or not.
    pub speeches: usize,
    /// Indices into [`TheatreViews::scenes`] of the scenes with a cue of this role, ascending.
    pub scenes: Vec<usize>,
}

/// A role's presence in one scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presence {
    /// Index into [`TheatreViews::roles`].
    pub role: usize,
    pub speeches: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageScene {
    /// Scene index, as `scene.goto` takes it.
    pub index: usize,
    pub heading: String,
    /// The scene's own number, else its place in its act, from 1.
    pub label: String,
    /// Index into [`TheatreViews::acts`].
    pub act: usize,
    /// Who speaks, in order of first cue in the scene.
    pub cast: Vec<Presence>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageAct {
    /// `None` for scenes that come before any act.
    pub title: Option<String>,
    /// Reading-order index of the act's structure point, as `structure.goto` takes it.
    pub point: Option<usize>,
    /// Indices into [`TheatreViews::scenes`], consecutive.
    pub scenes: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TheatreViews {
    pub acts: Vec<StageAct>,
    pub scenes: Vec<StageScene>,
    pub roles: Vec<Role>,
}

/// The key a cue is compared by when no bible names it: the voices key (name without extensions, in
/// capitals), composed like the bible's alias key so decomposed accents do not split a role.
fn cue_key(cue: &str) -> String {
    character_key(cue).nfc().collect()
}

/// The theatre views of `script`, or `None` when it is not a play. `identify` names the bible
/// character a cue belongs to, so aliases of one character are one role.
pub fn derive(script: &Script, identify: &dyn Fn(&str) -> Option<Identity>) -> Option<TheatreViews> {
    script.settings.theatre?;
    let mut v = TheatreViews::default();
    let mut points = 0;
    let mut open_act: Option<usize> = None;
    for p in &script.paras {
        for sp in &p.structure {
            if sp.kind == StructureKind::Act {
                open_act = Some(v.acts.len());
                v.acts.push(StageAct { title: Some(sp.title.clone()), point: Some(points), scenes: Vec::new() });
            }
            points += 1;
        }
        match p.element {
            Element::SceneHeading => {
                let act = *open_act.get_or_insert_with(|| {
                    v.acts.push(StageAct { title: None, point: None, scenes: Vec::new() });
                    v.acts.len() - 1
                });
                let index = v.scenes.len();
                let in_act = v.acts.get(act).map_or(0, |a| a.scenes.len()) + 1;
                let label = p.scene_number.clone().unwrap_or_else(|| in_act.to_string());
                v.scenes.push(StageScene { index, heading: p.text.clone(), label, act, cast: Vec::new() });
                if let Some(a) = v.acts.get_mut(act) {
                    a.scenes.push(index);
                }
            }
            Element::Character => cue(&mut v, &p.text, identify),
            _ => {}
        }
    }
    for sp in &script.structure_tail {
        if sp.kind == StructureKind::Act {
            v.acts.push(StageAct { title: Some(sp.title.clone()), point: Some(points), scenes: Vec::new() });
        }
        points += 1;
    }
    Some(v)
}

fn cue(v: &mut TheatreViews, text: &str, identify: &dyn Fn(&str) -> Option<Identity>) {
    if character_name(text).is_empty() {
        return;
    }
    let (key, name) = match identify(text) {
        Some(i) => (format!("bible:{}", i.id), i.name),
        None => (format!("cue:{}", cue_key(text)), character_name(text)),
    };
    let role = match v.roles.iter().position(|r| r.key == key) {
        Some(r) => r,
        None => {
            v.roles.push(Role { key, name, speeches: 0, scenes: Vec::new() });
            v.roles.len() - 1
        }
    };
    if let Some(r) = v.roles.get_mut(role) {
        r.speeches += 1;
    }
    let Some(scene) = v.scenes.len().checked_sub(1) else { return };
    if let Some(r) = v.roles.get_mut(role)
        && r.scenes.last() != Some(&scene)
    {
        r.scenes.push(scene);
    }
    if let Some(s) = v.scenes.get_mut(scene) {
        match s.cast.iter_mut().find(|c| c.role == role) {
            Some(c) => c.speeches += 1,
            None => s.cast.push(Presence { role, speeches: 1 }),
        }
    }
}

#[cfg(test)]
mod tests {
    use scriptcraft_doc::{Para, StructurePoint, TheatreStyle};

    use super::*;

    const NONE: &dyn Fn(&str) -> Option<Identity> = &|_| None;

    /// A play from `(element, text)` rows; the text is kept as given (no capitals forced on cues).
    fn play(rows: &[(Element, &str)]) -> Script {
        let mut s = Script::new();
        s.paras = rows
            .iter()
            .map(|(e, t)| {
                let mut p = Para::new(*e, *t);
                p.text = (*t).to_string();
                p
            })
            .collect();
        s.settings.set_theatre_style(TheatreStyle::Centered);
        s
    }

    fn act(s: &mut Script, para: usize, title: &str) {
        s.paras[para].structure.push(StructurePoint::new(StructureKind::Act, title, "", None));
    }

    fn cast_names(v: &TheatreViews, scene: usize) -> Vec<(String, usize)> {
        v.scenes[scene].cast.iter().map(|c| (v.roles[c.role].name.clone(), c.speeches)).collect()
    }

    use Element::{Character as C, Dialogue as D, SceneHeading as H};

    #[test]
    fn a_scene_with_two_speakers_and_a_repeat_has_two_roles() {
        let s = play(&[(H, "SCENE 1"), (C, "ARMAND"), (D, "a"), (C, "JULIETTE"), (D, "b"), (C, "ARMAND"), (D, "c")]);
        let v = derive(&s, NONE).unwrap();
        assert_eq!(cast_names(&v, 0), [("ARMAND".to_string(), 2), ("JULIETTE".to_string(), 1)]);
        assert_eq!(v.roles.len(), 2);
        assert_eq!((v.roles[0].speeches, v.roles[0].scenes.clone()), (2, vec![0]));
    }

    #[test]
    fn a_cue_with_an_extension_is_its_base_role() {
        let s = play(&[(H, "SCENE 1"), (C, "MARC"), (D, "a"), (C, "MARC (V.O.)"), (D, "b"), (C, "MARC (CONT'D) ^"), (D, "c")]);
        let v = derive(&s, NONE).unwrap();
        assert_eq!(v.roles.len(), 1);
        assert_eq!((v.roles[0].name.as_str(), v.roles[0].speeches), ("MARC", 3));
    }

    #[test]
    fn case_and_composition_forms_of_a_name_are_one_role() {
        let s = play(&[(H, "SCENE 1"), (C, "ZO\u{c9}"), (D, "a"), (C, "Zo\u{e9}"), (D, "b"), (C, "ZOE\u{301}"), (D, "c"), (C, "ZOE"), (D, "d")]);
        let v = derive(&s, NONE).unwrap();
        assert_eq!(v.roles.iter().map(|r| (r.name.as_str(), r.speeches)).collect::<Vec<_>>(), [("ZO\u{c9}", 3), ("ZOE", 1)]);
    }

    #[test]
    fn acts_group_their_scenes_in_order() {
        let mut s = play(&[(H, "S"), (C, "A"), (D, "x"), (H, "S"), (H, "S"), (C, "B"), (D, "y"), (H, "S")]);
        act(&mut s, 3, "ACTE I");
        act(&mut s, 7, "ACTE II");
        s.structure_tail.push(StructurePoint::new(StructureKind::Act, "ACTE III", "", None));
        let v = derive(&s, NONE).unwrap();
        let acts: Vec<_> = v.acts.iter().map(|a| (a.title.as_deref(), a.point, a.scenes.clone())).collect();
        assert_eq!(
            acts,
            [(None, None, vec![0]), (Some("ACTE I"), Some(0), vec![1, 2]), (Some("ACTE II"), Some(1), vec![3]), (Some("ACTE III"), Some(2), vec![])]
        );
        let labels: Vec<_> = v.scenes.iter().map(|x| (x.act, x.label.as_str())).collect();
        assert_eq!(labels, [(0, "1"), (1, "1"), (1, "2"), (2, "1")]);
        for a in &v.acts {
            let n = a.point.unwrap_or(0);
            assert!(a.point.is_none() || s.structure_point(n).is_some_and(|p| Some(p.title.as_str()) == a.title.as_deref()));
        }
    }

    #[test]
    fn a_script_that_is_not_a_play_has_no_views() {
        let mut s = play(&[(H, "S"), (C, "A"), (D, "x")]);
        assert!(derive(&s, NONE).is_some());
        s.settings.theatre = None;
        assert_eq!(derive(&s, NONE), None);
    }

    #[test]
    fn a_cue_before_the_first_scene_counts_a_speech_but_no_scene() {
        let s = play(&[(C, "ARMAND"), (D, "x"), (H, "S"), (C, "JULIETTE"), (D, "y")]);
        let v = derive(&s, NONE).unwrap();
        assert_eq!(v.roles.iter().map(|r| (r.name.as_str(), r.speeches, r.scenes.len())).collect::<Vec<_>>(), [("ARMAND", 1, 0), ("JULIETTE", 1, 1)]);
        assert_eq!(cast_names(&v, 0), [("JULIETTE".to_string(), 1)]);
    }

    #[test]
    fn an_empty_cue_is_nobody_and_a_play_with_no_scene_still_derives() {
        let s = play(&[(C, "(beat)"), (D, "x")]);
        let v = derive(&s, NONE).unwrap();
        assert!(v.roles.is_empty() && v.scenes.is_empty() && v.acts.is_empty());
        assert_eq!(derive(&play(&[]), NONE), Some(TheatreViews::default()));
    }

    #[test]
    fn the_bible_merges_the_names_of_one_character() {
        let s = play(&[(H, "S"), (C, "LE COMTE"), (D, "x"), (H, "S"), (C, "COMTE (V.O.)"), (D, "y"), (C, "ARMAND"), (D, "z")]);
        let identify = |cue: &str| {
            let n = character_name(cue);
            (n == "LE COMTE" || n == "COMTE").then(|| Identity { id: "c1".into(), name: "LE COMTE".into() })
        };
        let v = derive(&s, &identify).unwrap();
        assert_eq!(
            v.roles.iter().map(|r| (r.name.as_str(), r.speeches, r.scenes.clone())).collect::<Vec<_>>(),
            [("LE COMTE", 2, vec![0, 1]), ("ARMAND", 1, vec![1])]
        );
    }
}
