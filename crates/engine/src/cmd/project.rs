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
            .params(r#"{"scene": "<scene id>", "status": "idea"|"in_progress"|"written"|"to_rewrite"|null, "objective": string, "conflict": string, "stakes": string, "turning_point": string, "timeline": n|null (story day), "extra_characters": ["<bible character id>"]} (only the fields given change; one undo step; needs a project)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.create", "Add Project Note", "Edit", pf::annotation::create)
            .params(r#"{"anchor": {"kind": "document"} | {"kind": "scene", "scene": "<scene id>"} | {"kind": "block", "block": "<block id>"} | {"kind": "selection"} (the selection, inside one block; or with "block", "start", "end"), "text": string, "category": "personal"|"editorial"|"staging"|"production", "private": bool, "author": string, "origin": "human"|"ai"} (one undo step; needs a project)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.edit", "Edit Project Note", "Edit", pf::annotation::edit)
            .params(r#"{"id": "<note id>", "text": string, "category": string, "private": bool, "author": string} (a new text keeps the old one in the note's history; one undo step)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.setStatus", "Resolve Project Note", "Edit", pf::annotation::set_status)
            .params(r#"{"id": "<note id>", "status": "open"|"resolved"}"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.delete", "Delete Project Note", "Edit", pf::annotation::delete)
            .params(r#"{"id": "<note id>"}"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.reanchor", "Move Project Note", "Edit", pf::annotation::reanchor)
            .params(r#"{"id": "<note id>", "anchor": as annotation.create} (the repair of a note whose block is gone or whose passage changed)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.detach", "Keep Note as General Note", "Edit", pf::annotation::detach)
            .params(r#"{"id": "<note id>"} (the note becomes a note of the document: it keeps its text and leaves "Links to check")"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.restoreRevision", "Restore Project Note Version", "Edit", pf::annotation::restore_revision)
            .params(r#"{"id": "<note id>", "index": n (0 = the newest earlier version)} (an edit: the text it replaces is kept)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.attachMedia", "Attach to Project Note", "Edit", pf::annotation_media::attach_media)
            .params(r#"{"id": "<note id>", "kind": "image", "path": "<PNG or JPEG file>" | "kind": "link", "url": "<http(s) address>", "caption": string} (an image is stored once in the project package, at most 20 MiB and 64 megapixels; a link is kept as text and never fetched; at most 8 per note; one undo step)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.detachMedia", "Remove Attachment from Project Note", "Edit", pf::annotation_media::detach_media)
            .params(r#"{"id": "<note id>", "index": n (0 = the first attachment)} (an image's file stays in the package; one undo step)"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.suggestAnchors", "Where Are the Note's Words", "View", pf::annotation_media::suggest_anchors)
            .params(r#"{"id": "<note id>"} returns {"id", "suggestions": [{"block", "para", "start", "end", "text"}]} for a note whose block is gone or whose passage changed; changes nothing, the author confirms one with annotation.reanchor"#)
            .pure()
            .human_only(),
        CommandSpec::new("annotation.list", "Project Notes", "View", pf::annotation::list)
            .params(r#"{} returns [{"id", "anchor", "text", "category", "private", "status", "state": "resolved"|"ambiguous"|"orphaned"|"passage_lost", "para", "range", "sceneId", "revisions", ...}]"#)
            .pure()
            .human_only(),
        CommandSpec::new("project.listBackups", "Project Database Backups", "File", pf::backups::list)
            .params(r#"{"root": "<project folder>" (default: the open project)} returns {"root", "supportedSchema", "backups": [{"path", "name", "kind": "preMigration"|"daily"|"safetyCopy", "schema", "takenAt", "size", "restorable"}]}, newest first"#)
            .pure()
            .human_only(),
        CommandSpec::new("project.restoreBackup", "Restore Project Backup", "File", pf::backups::restore)
            .params(r#"{"path": "<a file listed by project.listBackups>", "root": "<project folder>" (default: the open project; another folder replaces the open project once restored)} replaces the project database (bible, notes, scene sheets, versions index) with the copy after keeping the current one in backups/db/; the script text is not written; the project is reopened and identity reconciled with the text; not an undo step; refused while unsaved changes exist"#)
            .pure()
            .human_only(),
        CommandSpec::new("project.identityReview", "Links to Check", "File", |s, _| pf::identity_review(s))
            .params(r#"{} returns {"pending": [{"old", "oldText", "candidates", "links"}], "others": n, "dangling": [...], "resolved": [...], "counts": {...}}"#)
            .pure(),
        CommandSpec::new("project.confirmBlock", "Confirm Block Identity", "Edit", pf::confirm_block)
            .params(r#"{"old": "<saved block id>", "same": bool, "candidate": "<paragraph id>" (when several could be it)} (one undo step; kept at the next save)"#)
            .pure()
            .human_only(),
    ]
}
