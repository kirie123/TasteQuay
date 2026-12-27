//! A client may exit while a native confirmation prompt is open.
//! Only the subprocess and library created by this test are affected.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};
use tastequay::{backup, restore, Access, Store};
use tempfile::tempdir;

struct Host {
    child: Child,
    output: BufReader<ChildStdout>,
    seq: u32,
}
impl Host {
    fn start(dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_tastequay"))
            .arg("--home")
            .arg(dir)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut host = Self {
            child,
            output,
            seq: 0,
        };
        let init = host.rpc(
            "initialize",
            json!({
                "protocolVersion":"2025-11-25","clientInfo":{"name":"smoke","version":"0"},
                "capabilities":{"elicitation":{"form":{}}}
            }),
        );
        assert!(init["result"]["capabilities"]["tools"].is_object());
        writeln!(
            host.child.stdin.as_mut().unwrap(),
            "{}",
            json!({
                "jsonrpc":"2.0","method":"notifications/initialized"
            })
        )
        .unwrap();
        host
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.seq += 1;
        writeln!(
            self.child.stdin.as_mut().unwrap(),
            "{}",
            json!({
                "jsonrpc":"2.0","id":self.seq,"method":method,"params":params
            })
        )
        .unwrap();
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0);
        let message: Value = serde_json::from_str(&line).unwrap();
        assert!(message.get("error").is_none(), "{message}");
        message
    }
    fn action(&mut self, op: &str, args: Value) -> Value {
        let msg = self.rpc(
            "tools/call",
            json!({"name":"taste_action","arguments":{"op":op,"args":args}}),
        );
        assert_eq!(msg["result"]["isError"], false, "{msg}");
        serde_json::from_str(msg["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn online_snapshot_and_abrupt_disconnect_keep_acknowledged_writes_only() {
    let d = tempdir().unwrap();
    let root = d.path().join("test library");
    let mut host = Host::start(&root);
    let session = host.action(
        "session_manage",
        json!({"action":"create","project":"demo","artifact_type":"poster",
        "title":"邀请","goal":"说明演示目标"}),
    );
    let sid = &session["session_id"];
    for title in ["first", "second"] {
        host.action(
            "candidate_submit",
            json!({"session_id":sid,"round":1,"title":title,"artifact":{"text":title}}),
        );
    }
    let rev = host.action("review_request", json!({"session_id":sid,"round":1}));
    let snap = d.path().join("live.sqlite3");
    backup(&root, &snap).unwrap();
    let item = host.action(
        "taste_learn",
        json!({"project":"demo","artifact_type":"poster",
        "aspect":"语气","rule":"克制","reason":"保持可信"}),
    );
    let prompt = host.rpc(
        "tools/call",
        json!({"name":"taste_action","arguments":{"op":"taste_confirm",
        "args":{"preference_id":item["preference_id"]}}}),
    );
    assert_eq!(prompt["method"], "elicitation/create");
    // Force process exit while the prompt is unanswered, without sending EOF.
    drop(host);

    let restored = d.path().join("from snapshot");
    restore(&restored, &snap).unwrap();
    let before = Store::open(&restored).unwrap();
    let live = Store::open(&root).unwrap();
    for db in [&live, &before] {
        let report = db.doctor(true).unwrap();
        assert_eq!(report["hashes_checked"], 2);
        assert_eq!(report["stats"]["confirmed"], 0);
        assert_eq!(report["stats"]["pending"], 1);
    }
    assert_eq!(before.stats().unwrap()["proposed"], 0);
    assert_eq!(live.stats().unwrap()["proposed"], 1);
    let board = |db: &Store| {
        db.call(
            "review_get",
            json!({"review_id":rev["review_id"],"preview":true}),
            &Access::default(),
        )
        .unwrap()
    };
    assert_eq!(board(&before), board(&live));
    let mut resumed = Host::start(&root);
    let answer = resumed.action(
        "review_record",
        json!({"review_id":rev["review_id"],
        "decision":"select","base_candidate":"B","user_reply":"选 B，定稿"}),
    );
    assert_eq!(answer["base_candidate"], board(&before)["labels"]["B"]);
    assert_eq!(live.stats().unwrap()["pending"], 0);
    assert_eq!(before.stats().unwrap()["pending"], 1);
    assert_eq!(live.stats().unwrap()["confirmed"], 0);
}
