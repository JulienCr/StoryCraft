//! `.storycraft` project commands. `file.open` and `file.save` also reach a project (see `file.rs`).
//! The browser build has no project package: these commands are not registered there.

use crate::CommandSpec;

#[cfg(target_arch = "wasm32")]
pub fn specs() -> Vec<CommandSpec> {
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn specs() -> Vec<CommandSpec> {
    use crate::project_file as pf;

    vec![
        CommandSpec::new("project.create", "Create Enriched Project", "File", pf::create)
            .params(r#"{"path": "<folder>/<Name>.storycraft", "name": string, "allowLossy": bool, "allowNative": bool, "convertTo": "utf-8"} copies the open script into the new project (the original file is not touched)"#)
            .pure(),
        CommandSpec::new("project.save", "Save Project", "File", pf::save)
            .params(r#"{"allowLossy": bool, "allowNative": bool, "convertTo": "utf-8", "overwriteExternal": bool, "retry": bool, "keepDiskFile": bool (after a diverged interrupted save: keep and reload the disk file), "restoreJournaledText": bool (after a diverged interrupted save: write the journaled text over the file, keeping a copy of the file first)}"#)
            .pure(),
        CommandSpec::new("project.close", "Close Project", "File", pf::close)
            .params(r#"{"discardAutosave": bool} (unsaved changes are given up when true)"#)
            .pure(),
        CommandSpec::new("project.status", "Project Status", "File", |s, _| pf::status(s)).pure(),
        CommandSpec::new("project.autosave", "Autosave Project", "File", |s, _| pf::autosave(s)).pure(),
        CommandSpec::new("project.restoreAutosave", "Restore Autosave", "File", |s, _| pf::restore_autosave(s)).pure(),
        CommandSpec::new("project.discardAutosave", "Discard Autosave", "File", |s, _| pf::discard_autosave(s)).pure(),
        CommandSpec::new("project.discardPristine", "Delete Original Copy", "File", |s, _| pf::discard_pristine(s))
            .pure(),
        CommandSpec::new("project.applyPatches", "Edit Project Data", "Edit", pf::apply_patches)
            .params(r#"{"patches": [{"table": string, "id": string, "expect": json|null, "value": json|null}]} (one undo step)"#)
            .pure()
            .human_only(),
        CommandSpec::new("bible.apply", "Edit Story Bible", "Edit", pf::bible_apply)
            .params(r#"{"patches": [{"table": "bible_*", "id": string, "expect": json|null, "value": json|null}], "action": "edit"|"rename", "edits": [{"para": n, "start": n, "end": n, "expected": string, "replacement": string}] (rename only)} (one undo step for the rows and the text; refused when a row would be canonical without a confirmation)"#)
            .pure()
            .human_only(),
        CommandSpec::new("scene.setSheet", "Edit Scene Sheet", "Edit", pf::set_scene_sheet)
            .params(r#"{"scene": "<scene id>", "objective": string, "conflict": string, "stakes": string, "turning_point": string, "timeline": n|null (story day), "extra_characters": ["<bible character id>"]} (only the fields given change; one undo step; needs a project)"#)
            .pure()
            .human_only(),
        CommandSpec::new("project.identityReview", "Links to Check", "File", |s, _| pf::identity_review(s))
            .params(r#"{} returns {"pending": [{"old", "oldText", "candidates", "links"}], "others": n, "dangling": [...], "resolved": [...], "counts": {...}}"#)
            .pure(),
        CommandSpec::new("project.confirmBlock", "Confirm Block Identity", "Edit", pf::confirm_block)
            .params(r#"{"old": "<saved block id>", "same": bool, "candidate": "<paragraph id>" (when several could be it)} (one undo step; kept at the next save)"#)
            .pure(),
    ]
}
