use serde_json::{Value, json};

use crate::{Headless, Server};

fn call(s: &mut Server, msg: Value) -> Value {
    serde_json::from_str(&s.handle_line(&msg.to_string()).unwrap()).unwrap()
}

#[test]
fn lifecycle_and_tools() {
    let mut s = Server::new(Box::new(Headless::default()));
    let r = call(&mut s, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}));
    assert_eq!(r["result"]["serverInfo"]["name"], "scriptcraft");
    assert!(s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    assert!(s.is_initialized());
    let tools = call(&mut s, json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
    assert!(tools["result"]["tools"].as_array().unwrap().len() >= 6);
    let steps = json!([
        {"command": "text.insert", "params": {"text": "int. diner - night"}},
        {"command": "text.enter"},
        {"command": "text.insert", "params": {"text": "Rain."}},
        {"command": "text.tab"},
        {"command": "text.insert", "params": {"text": "margo"}},
        {"command": "text.enter"},
        {"command": "text.insert", "params": {"text": "Coffee?"}},
    ]);
    let r = call(&mut s, json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "batch", "arguments": {"steps": steps}}}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    let r = call(&mut s, json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "get_fountain", "arguments": {}}}));
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("INT. DINER - NIGHT\n\nRain.\n\nMARGO\nCoffee?"), "{text}");
    let r = call(
        &mut s,
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "screenshot", "arguments": {"path": "/tmp/x.png"}}}),
    );
    assert_eq!(r["result"]["isError"], true);
    let r = call(&mut s, json!({"jsonrpc": "2.0", "id": 6, "method": "resources/read", "params": {"uri": "scriptcraft://script"}}));
    assert!(r["result"]["contents"][0]["text"].as_str().unwrap().contains("MARGO"));
}

#[test]
fn bad_messages() {
    let mut s = Server::new(Box::new(Headless::default()));
    for bad in [
        "{",
        "[]",
        "5",
        r#"{"id":1}"#,
        r#"{"id":[1],"method":"ping"}"#,
        r#"{"id":1,"method":"nope"}"#,
        r#"{"id":1,"method":"tools/call","params":{"name":"execute","arguments":5}}"#,
    ] {
        let r = s.handle_line(bad).unwrap();
        assert!(r.contains("error") || r.contains("isError"), "{bad}: {r}");
    }
}

fn execute(s: &mut Server, id: u64, command: &str, params: Value) -> Value {
    call(
        s,
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": "execute", "arguments": {"command": command, "params": params}}}),
    )
}

#[test]
fn cli_and_mcp_saves_are_never_lossy_by_default() {
    let dir = std::env::temp_dir().join(format!("storycraft-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("night.fountain");
    let original = "Title: Night\n\nINT. A - DAY\n\nOne. /* keep me */\n";
    std::fs::write(&file, original).unwrap();
    let path = file.display().to_string();

    let mut s = Server::new(Box::new(Headless::default()));
    assert_eq!(execute(&mut s, 1, "file.open", json!({"path": path}))["result"]["isError"], false);
    assert_eq!(execute(&mut s, 2, "title.set", json!({"field": "author", "value": "Someone"}))["result"]["isError"], false);

    let r = execute(&mut s, 3, "file.save", json!({}));
    assert_eq!(r["result"]["isError"], true, "{r}");
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("allowLossy") && text.contains("title page"), "the error must say what lifts it and why: {text}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original, "a refused save must not write");

    let r = execute(&mut s, 4, "file.save", json!({"allowLossy": true}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("keep me"));
    assert!(dir.join(".storycraft-pristine").is_dir(), "the original goes next to the file when there is no data folder");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_latin1_file_needs_an_explicit_encoding_over_mcp() {
    let dir = std::env::temp_dir().join(format!("storycraft-mcp-enc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("cafe.fountain");
    std::fs::write(&file, b"INT. CAFE - DAY\n\nLe caf\xE9.\n").unwrap();
    let path = file.display().to_string();
    let mut s = Server::new(Box::new(Headless::default()));
    let r = execute(&mut s, 1, "file.open", json!({"path": path}));
    assert_eq!(r["result"]["isError"], true);
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("encoding"));
    let r = execute(&mut s, 2, "file.open", json!({"path": path, "encoding": "latin1"}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn tool(s: &mut Server, id: u64, name: &str, args: Value) -> Value {
    call(s, json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}}))
}

#[test]
fn an_agent_creates_and_reopens_a_project_and_the_original_stays_put() {
    let dir = std::env::temp_dir().join(format!("storycraft-mcp-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("night.fountain");
    let text = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n";
    std::fs::write(&file, text).unwrap();
    let root = dir.join("Night.storycraft");

    let mut s = Server::new(Box::new(Headless::default()));
    let r = tool(&mut s, 1, "execute", json!({"command": "file.open", "params": {"path": file.to_str().unwrap()}}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    let r = tool(&mut s, 2, "execute", json!({"command": "project.create", "params": {"path": root.to_str().unwrap()}}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "the original is untouched");
    let r = tool(&mut s, 3, "execute", json!({"command": "collab.host"}));
    assert_eq!(r["result"]["isError"], true, "collaboration is refused while a project is open: {r}");
    drop(s);

    let mut s = Server::new(Box::new(Headless::default()));
    let r = tool(&mut s, 1, "execute", json!({"command": "file.open", "params": {"path": root.to_str().unwrap()}}));
    assert_eq!(r["result"]["isError"], false, "{r}");
    let r = tool(&mut s, 2, "execute", json!({"command": "project.status"}));
    assert_eq!(r["result"]["structuredContent"]["result"]["open"], true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_commands_that_write_project_rows_are_not_available_to_agents() {
    let mut s = Server::new(Box::new(Headless::default()));
    let patch = json!({"patches": [{"table": "bible_fact", "id": "f-1", "expect": null, "value": {}}]});
    for command in [
        "bible.apply",
        "project.applyPatches",
        "scene.setSheet",
        "structure.sectionsToScenes",
        "project.confirmBlock",
        "project.restoreBackup",
        "project.listBackups",
        "annotation.create",
        "annotation.edit",
        "annotation.setStatus",
        "annotation.delete",
        "annotation.reanchor",
        "annotation.detach",
        "annotation.restoreRevision",
        "annotation.attachMedia",
        "annotation.detachMedia",
        "annotation.suggestAnchors",
        "annotation.list",
        "ai.proposal.accept",
        "ai.proposal.refuse",
        "ai.proposal.record",
        "ai.audit.write",
        "ai.ceiling.set",
        "version.list",
        "version.compare",
        "version.save",
        "version.label",
        "version.restore",
        "version.pin",
        "version.planPrune",
        "version.prune",
    ] {
        let r = execute(&mut s, 1, command, patch.clone());
        assert_eq!(r["result"]["isError"], true, "{command}: {r}");
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("person at the keyboard"), "{command} is refused by the MCP layer, not by the engine: {text}");
        let r = tool(&mut s, 2, "batch", json!({"steps": [{"command": command, "params": patch}]}));
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("person at the keyboard"), "{command} in a batch: {r}");
    }
    let listed = tool(&mut s, 3, "list_commands", json!({}));
    let text = listed["result"]["content"][0]["text"].as_str().unwrap();
    let hidden = [
        "bible.apply",
        "project.applyPatches",
        "scene.setSheet",
        "structure.sectionsToScenes",
        "project.confirmBlock",
        "project.restoreBackup",
        "project.listBackups",
        "annotation.create",
        "annotation.edit",
        "annotation.setStatus",
        "annotation.delete",
        "annotation.reanchor",
        "annotation.detach",
        "annotation.restoreRevision",
        "annotation.attachMedia",
        "annotation.detachMedia",
        "annotation.suggestAnchors",
        "annotation.list",
        "ai.proposal.accept",
        "ai.proposal.refuse",
        "ai.proposal.record",
        "ai.audit.write",
        "ai.ceiling.set",
        "version.list",
        "version.compare",
        "version.save",
        "version.label",
        "version.restore",
        "version.pin",
        "version.planPrune",
        "version.prune",
    ];
    assert!(text.contains("text.insert") && hidden.iter().all(|h| !text.contains(h)), "{text}");
}
