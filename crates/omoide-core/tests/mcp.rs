use std::fs;

use omoide_core::mcp::{handle_request, tool_definitions};
use omoide_core::{CapturedClip, Settings, Store};
use serde_json::{json, Value};

fn root() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "omoide-mcp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn tool_list_is_read_only() {
    let tools = tool_definitions();
    let names: Vec<_> = tools
        .iter()
        .filter_map(|tool| tool.get("name").and_then(|value| value.as_str()))
        .collect();
    assert_eq!(
        names,
        ["search_clips", "get_clip", "recent_clips", "clip_stats"]
    );
    assert!(names
        .iter()
        .all(|name| !name.contains("write") && !name.contains("delete")));
}

#[test]
fn tools_wrap_and_redact_clip_text() {
    let dir = root();
    let store = Store::open(dir.join("db"), dir.join("blobs")).unwrap();
    store
        .add(
            &CapturedClip::text("text", "token=abcdefghijklmnop deploy timeout"),
            "Terminal",
            "",
            false,
            None,
        )
        .unwrap()
        .unwrap();
    let settings = Settings::default();

    let response = handle_request(
        &store,
        &settings,
        "Terminal",
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "search_clips", "arguments": { "query": "deploy" } }
        }),
    )
    .unwrap();
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("<clipboard-data>"));
    assert!(text.contains("[redacted]"));
    assert!(text.contains("deploy timeout"));
    assert_eq!(response["result"]["isError"], false);

    let stats = handle_request(
        &store,
        &settings,
        "",
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "clip_stats" } }),
    )
    .unwrap();
    assert!(stats["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("\"total\": 1"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn redacts_before_truncating_agent_text() {
    let dir = root();
    let store = Store::open(dir.join("db"), dir.join("blobs")).unwrap();
    let text = format!("{} token=abcdefghijklmnop deploy", "x".repeat(3_980));
    store
        .add(
            &CapturedClip::text("text", text),
            "Terminal",
            "",
            false,
            None,
        )
        .unwrap()
        .unwrap();

    let response = handle_request(
        &store,
        &Settings::default(),
        "Terminal",
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "search_clips", "arguments": { "query": "deploy" } }
        }),
    )
    .unwrap();
    let output = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(output.contains("[redacted]"));
    assert!(!output.contains("abcdefghijklmnop"));
    let _ = fs::remove_dir_all(dir);
}

fn page_ids(response: &Value) -> Vec<i64> {
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    let start = text.find('[').unwrap();
    let end = text.rfind(']').unwrap();
    serde_json::from_str::<Vec<Value>>(&text[start..=end])
        .unwrap()
        .into_iter()
        .map(|clip| clip["id"].as_i64().unwrap())
        .collect()
}

fn call_recent(store: &Store, arguments: Value) -> Value {
    handle_request(
        store,
        &Settings::default(),
        "",
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "recent_clips", "arguments": arguments }
        }),
    )
    .unwrap()
}

#[test]
fn paginates_recent_clips_with_opaque_cursor() {
    let dir = root();
    let store = Store::open(dir.join("db"), dir.join("blobs")).unwrap();
    for index in 0..25 {
        store
            .add(
                &CapturedClip::text("text", format!("pagination clip {index}")),
                "Notepad",
                "",
                false,
                Some(1_800_000_000_000 + index),
            )
            .unwrap()
            .unwrap();
    }

    let first = call_recent(&store, json!({ "limit": 10 }));
    assert_eq!(page_ids(&first), (16..=25).rev().collect::<Vec<_>>());
    let first_cursor = first["result"]["nextCursor"].as_str().unwrap().to_owned();
    assert_ne!(first_cursor, "10");

    let second = call_recent(&store, json!({ "limit": 10, "cursor": first_cursor }));
    assert_eq!(page_ids(&second), (6..=15).rev().collect::<Vec<_>>());
    let second_cursor = second["result"]["nextCursor"].as_str().unwrap().to_owned();

    let third = call_recent(&store, json!({ "limit": 10, "cursor": second_cursor }));
    assert_eq!(page_ids(&third), (1..=5).rev().collect::<Vec<_>>());
    assert!(third["result"].get("nextCursor").is_none());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn search_clips_returns_a_cursor_when_more_results_exist() {
    let dir = root();
    let store = Store::open(dir.join("db"), dir.join("blobs")).unwrap();
    for index in 0..25 {
        store
            .add(
                &CapturedClip::text("text", format!("pagination needle {index}")),
                "VS Code",
                "",
                false,
                Some(1_800_000_000_000 + index),
            )
            .unwrap()
            .unwrap();
    }

    let response = handle_request(
        &store,
        &Settings::default(),
        "",
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "search_clips",
                "arguments": { "query": "pagination", "limit": 10 }
            }
        }),
    )
    .unwrap();
    assert_eq!(page_ids(&response).len(), 10);
    assert!(response["result"]["nextCursor"].is_string());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn rejects_malformed_cursors_without_pagination() {
    let dir = root();
    let store = Store::open(dir.join("db"), dir.join("blobs")).unwrap();
    let response = call_recent(&store, json!({ "limit": 10, "cursor": "not-a-cursor" }));
    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"].get("nextCursor").is_none());
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("invalid cursor"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn unknown_methods_return_protocol_errors() {
    let dir = root();
    let store = Store::open(dir.join("db"), dir.join("blobs")).unwrap();
    let response = handle_request(
        &store,
        &Settings::default(),
        "",
        &json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/write" }),
    )
    .unwrap();
    assert_eq!(response["error"]["code"], -32601);
    let _ = fs::remove_dir_all(dir);
}
