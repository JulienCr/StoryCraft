//! Script versions (SC-034b): list, compare, keep, name, restore (SC-034c1), pin and prune (SC-034c2). Reserved to the person at the keyboard:
//! an old text can hold passages the author cut and notes that were never meant to leave.
//! The browser build has no project package: these commands are not registered there.

use crate::CommandSpec;

#[cfg(target_arch = "wasm32")]
pub fn specs() -> Vec<CommandSpec> {
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn specs() -> Vec<CommandSpec> {
    use crate::project_file::versions as v;

    vec![
        CommandSpec::new("version.list", "Script Versions", "File", v::list)
            .params(r#"{} returns {"doc", "revision", "draft": {"dirty"}, "versions": [{"id": n|null, "revision": n|null, "kind": "checkpoint"|"manual"|"before_ai"|"before_restore"|"external"|"revision", "label", "pinned", "size", "takenAt", "textKept", "ai": [{"proposalId", "revision", "at", "withdrawn", "provider", "model", "requestId", "promptHash"}]}], "disk": {"bytes", "warnBytes", "over"}} newest first; a row with textKept false cannot be compared; "ai" lists the AI proposals a person accepted since the previous row"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.compare", "Compare Versions", "File", v::compare)
            .params(r#"{"a": side, "b": side (default "draft")} with side = "draft" | {"version": id} | {"revision": n}; the older of the two is compared with the newer, and the unsaved draft is always the newer → the compare.with result plus "older", "newer" (what each side is), "swapped", "scenes": [{"scene", "first", "count", "added", "removed", "changed", "moved"}], "unchangedScenes", "ai" (the proposals accepted between the two texts; a difference or a scene whose text holds one lists its positions in its own "ai"), and "coarse": true when the texts are too different to be told apart paragraph by paragraph"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.save", "Save a Version", "File", v::save)
            .params(r#"{"label": string} (a draft with unsaved changes is saved first; the version keeps the saved text and is never thinned)"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.restore", "Restore a Version", "File", v::restore)
            .params(r#"{"versionId": id} → {"restored": {what was put back}, "beforeRestore": {the pinned version taken of the session text first}}; one undo step, nothing written to the file until a save; notes, scene sheets and the bible do not change; a version whose text was not kept is refused"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.pin", "Pin a Version", "File", v::pin)
            .params(r#"{"version": id, "pinned": bool} (a pinned version is never offered for pruning)"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.planPrune", "Plan Freeing Version Space", "File", v::plan_prune)
            .params(r#"{"versionIds": [id]} → {"plan": {"requested", "rows" (texts that would be freed), "refused": [{"versionId", "why": "unknown"|"pinned"|"newest"|"already_pruned"}], "freed": [{"sha256", "bytes"}], "shared": [{"sha256", "bytes"} kept because another version holds them], "freedBytes"}}; reads only"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.prune", "Free Version Space", "File", v::prune)
            .params(r#"{"plan": the plan version.planPrune returned} → {"pruned": {"rows", "textsDeleted", "bytesFreed"}, "disk"}; refused as stale when the versions changed since the plan; the rows and their revisions stay, only the texts go; no undo"#)
            .pure()
            .human_only(),
        CommandSpec::new("version.label", "Name a Version", "File", v::label)
            .params(r#"{"version": id, "label": string | null (clears the name)}"#)
            .pure()
            .human_only(),
    ]
}
