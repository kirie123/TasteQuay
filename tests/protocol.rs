use serde_json::{json, Value};
use std::io::Cursor;
use tastequay::{
    catalog,
    mcp::{Protocol, MAX_LINE},
    Access, Store,
};
use tempfile::{tempdir, TempDir};

fn init(caps: Value, version: &str) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize",
    "params":{"capabilities":caps,"protocolVersion":version,"clientInfo":{"name":"test","version":"1"}}})
}
fn setup(caps: Value) -> (TempDir, Protocol) {
    let t = tempdir().unwrap();
    let mut p = Protocol::full(Store::open(t.path()).unwrap(), Access::default()).unwrap();
    let result = p.handle(init(caps, "2025-11-25")).unwrap();
    assert_eq!(result["result"]["protocolVersion"], "2025-11-25");
    (t, p)
}
fn invoke(p: &mut Protocol, name: &str, args: Value) -> Value {
    p.handle(json!({"jsonrpc":"2.0","id":"call-2","method":"tools/call","params":{"name":name,"arguments":args}})).unwrap()
}
fn propose(p: &mut Protocol) -> Value {
    let result = invoke(
        p,
        "taste_learn",
        json!({"project":"test","artifact_type":"poster","reason":"readable","rule":"black on white","aspect":"contrast"}),
    );
    let key = &result["result"]["structuredContent"]["preference_id"];
    assert!(key.is_string());
    json!({"preference_id":key})
}
#[test]
fn catalog_matches_host_contract() {
    let tools = catalog(false)["tools"].as_array().unwrap().clone();
    assert_eq!(tools.len(), 11);
    for t in &tools {
        assert_eq!(t["inputSchema"]["type"], "object");
        assert!(!t["inputSchema"].to_string().contains("$ref"));
        assert!(t["annotations"]["readOnlyHint"].is_boolean());
        assert_ne!(t["name"], "session_delete");
    }
}
#[test]
fn no_owner_capability_via_mcp_and_no_silent_approval() {
    let t = tempdir().unwrap();
    let mut p = Protocol::full(
        Store::open(t.path()).unwrap(),
        Access {
            owner: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        invoke(&mut p, "taste_list", json!({}))["error"]["code"],
        -32002
    );
    p.handle(init(json!({}), "2025-06-18"));
    assert_eq!(
        invoke(&mut p, "session_delete", json!({"session_id":"fake"}))["error"]["code"],
        -32602
    );
    let key = propose(&mut p);
    for name in ["taste_confirm", "taste_forget"] {
        assert_eq!(invoke(&mut p, name, key.clone())["result"]["isError"], true);
    }
    assert_eq!(
        invoke(&mut p, "taste_list", json!({}))["result"]["structuredContent"]["items"][0]
            ["status"],
        "proposed"
    );
}
#[test]
fn only_an_exact_accepted_callback_confirms_once() {
    let (_dir, mut p) = setup(json!({"elicitation":{"form":{}}}));
    let key = propose(&mut p);
    let prompt = invoke(&mut p, "taste_confirm", key.clone());
    assert_eq!(prompt["method"], "elicitation/create");
    let mut reply = json!({"jsonrpc":"2.0","id":"wrong","result":{"action":"accept","content":{"approve":true}}});
    assert!(p.handle(reply.clone()).is_none());
    reply["id"] = prompt["id"].clone();
    reply["result"]["content"]["approve"] = json!(false);
    assert_eq!(p.handle(reply.clone()).unwrap()["result"]["isError"], true);
    reply["result"]["content"]["approve"] = json!(true);
    assert!(p.handle(reply.clone()).is_none());
    let prompt = invoke(&mut p, "taste_confirm", key.clone());
    reply["id"] = prompt["id"].clone();
    let confirmed = p.handle(reply.clone()).unwrap();
    assert_eq!(confirmed["id"], "call-2");
    assert_eq!(
        confirmed["result"]["structuredContent"]["status"],
        "confirmed"
    );
    let del = invoke(&mut p, "taste_forget", key);
    assert!(p.handle(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"call-2"}})).is_none());
    reply["id"] = del["id"].clone();
    assert!(p.handle(reply).is_none());
    assert_eq!(
        invoke(&mut p, "taste_list", json!({}))["result"]["structuredContent"]["items"][0]
            ["status"],
        "confirmed"
    );
}
#[test]
fn invalid_lines_recover_without_breaking_stdio() {
    let (_dir, mut p) = setup(json!({}));
    let mut input = b"bad json\n".to_vec();
    input.extend(vec![b'x'; MAX_LINE + 50]);
    input.extend(b"\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    input.extend(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n");
    let mut out = vec![];
    p.run(Cursor::new(input), &mut out).unwrap();
    let msgs: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|v| serde_json::from_str(v).unwrap())
        .collect();
    assert_eq!(msgs.len(), 3);
    assert_eq!(msgs[0]["error"]["code"], -32700);
    assert_eq!(msgs[1]["error"]["code"], -32600);
    assert_eq!(msgs[2]["id"], 7);
}
#[test]
fn malformed_calls_and_extra_fields_are_rejected() {
    let (_dir, mut p) = setup(json!({}));
    let reply = invoke(
        &mut p,
        "session_manage",
        json!({"action":"create","title":"oops","unrelated":17}),
    );
    assert_eq!(reply["result"]["isError"], true);
    let reply = invoke(&mut p, "session_manage", json!(false));
    assert_eq!(reply["error"]["code"], -32602);
    assert_eq!(
        invoke(&mut p, "taste_list", json!({"limit":999}))["result"]["isError"],
        true
    );
    assert_eq!(
        invoke(
            &mut p,
            "taste_recall",
            json!({"artifact_type":"poster","byte_budget":1000000})
        )["result"]["isError"],
        true
    );
}
#[test]
fn legacy_client_gets_text_result_without_structured_content() {
    let t = tempdir().unwrap();
    let mut p = Protocol::full(Store::open(t.path()).unwrap(), Access::default()).unwrap();
    p.handle(init(json!({}), "2024-11-05"));
    let done = invoke(&mut p, "session_manage", json!({"action":"list"}));
    assert!(done["result"].get("structuredContent").is_none());
    assert_eq!(done["result"]["content"][0]["type"], "text");
}
