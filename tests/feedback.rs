use rusqlite::Connection;
use serde_json::{json, Value};
use tastequay::{backup, mcp::Protocol, restore, Access, Result, Store};
use tempfile::{tempdir, TempDir};
fn db() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let db = Store::open(dir.path()).unwrap();
    (dir, db)
}
fn owner(db: &Store, name: &str, v: Value) -> Value {
    db.call(
        name,
        v,
        &Access {
            owner: true,
            ..Default::default()
        },
    )
    .unwrap()
}
fn action(db: &Store, name: &str, v: Value) -> Result<Value> {
    let r = db.call_compact(
        "taste_action",
        json!({"op":name,"args":v}),
        &Access::default(),
    )?;
    assert!(r.to_string().len() <= 2048);
    Ok(r)
}
fn cap(db: &Store, mode: &str) {
    assert_eq!(
        owner(db, "capture", json!({"project":"x","mode":mode}))["capture"],
        mode
    );
}
fn detail(db: &Store, id: &Value) -> Value {
    db.call_compact(
        "taste_open",
        json!({"id":id,"part":"detail"}),
        &Access::default(),
    )
    .unwrap()
}
fn recall(db: &Store, q: Value) -> Value {
    db.call_compact("taste_recall", q, &Access::default())
        .unwrap()
}
fn req(p: &mut Protocol, op: &str, args: Value) -> Value {
    p.handle(json!({"jsonrpc":"2.0","id":17,"method":"tools/call","params":{"name":"taste_action","arguments":{"op":op,"args":args}}})).unwrap()
}
fn respond(p: &mut Protocol, r: &Value, approve: bool) -> Value {
    p.handle(json!({"jsonrpc":"2.0","id":r["id"],"result":{"action":"accept","content":{"approve":approve}}})).unwrap()
}
#[test]
fn only_a_person_can_authorize_capture() {
    let (_d, db) = db();
    let cfg = json!({"project":"x","mode":"feedback"});
    assert!(action(&db, "capture", cfg.clone()).is_err());
    let mut p = Protocol::new(
        db.clone(),
        Access {
            owner: true,
            ..Default::default()
        },
    )
    .unwrap();
    p.handle(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{"elicitation":{"form":{}}}}})).unwrap();
    let q = json!({"project":"x","artifact_type":"avatar"});
    let v = recall(&db, q.clone());
    let ask = req(&mut p, "capture", cfg.clone());
    assert_eq!(ask["method"], "elicitation/create");
    assert!(ask["params"]["message"]
        .as_str()
        .unwrap()
        .contains("不附作品文件"));
    assert_eq!(respond(&mut p, &ask, false)["result"]["isError"], true);
    assert_eq!(recall(&db, q.clone()), v);
    let ask = req(&mut p, "capture", cfg);
    assert_eq!(respond(&mut p, &ask, true)["result"]["isError"], false);
    assert_eq!(recall(&db, q.clone())["capture"], "feedback");
    assert_ne!(recall(&db, q)["etag"], v["etag"]);
    assert_eq!(
        action(&db, "capture", json!({"project":"other"})).unwrap()["capture"],
        "off"
    );
    let ask = req(&mut p, "capture", json!({"project":"x","mode":"artifacts"}));
    assert!(ask["params"]["message"].as_str().unwrap().contains("原稿"));
    assert_eq!(respond(&mut p, &ask, false)["result"]["isError"], true);
    assert_eq!(
        req(&mut p, "capture", json!({"project":"x","mode":"wrong"}))["result"]["isError"],
        true
    );
}
#[test]
fn one_off_edits_never_become_rules_or_force_review() {
    let (_d, db) = db();
    let mut input = json!({"project":"x","artifact_type":"avatar","channel":"profile","aspect":"contrast","user_reply":"太突兀了","hypothesis":"Maybe saturation","event_id":"draft1"});
    assert!(action(&db, "observe", input.clone()).is_err());
    cap(&db, "feedback");
    input["artifact"] = json!({"text":"secret"});
    assert!(action(&db, "observe", input.clone()).is_err());
    assert_eq!(db.stats().unwrap()["assets"], 0);
    input.as_object_mut().unwrap().remove("artifact");
    let first = action(&db, "observe", input.clone()).unwrap();
    assert_eq!(action(&db, "observe", input.clone()).unwrap(), first);
    input["user_reply"] = json!("different");
    assert!(action(&db, "observe", input).is_err());
    let oid = &first["observation_id"];
    assert_eq!(detail(&db, oid)["hypothesis"], "Maybe saturation");
    let mut q =
        json!({"project":"x","artifact_type":"avatar","channel":"profile","byte_budget":512});
    let plain = recall(&db, q.clone());
    assert!(plain.get("observations").is_none());
    assert_eq!(plain["preferences"], json!([]));
    q["include_observations"] = json!(true);
    let v = recall(&db, q.clone());
    assert_eq!(v["observations"][0]["user_reply"], "太突兀了");
    assert_eq!(v["observations"][0]["status"], "unconfirmed");
    assert!(!v.to_string().contains("saturation"));
    assert!(v.to_string().len() <= 512);
    for (k, value) in [
        ("project", json!("y")),
        ("project", json!("")),
        ("audience", json!("stranger")),
        ("artifact_type", json!("poster")),
        ("channel", json!("other")),
        ("skip_aspects", json!(["contrast"])),
    ] {
        let mut other = q.clone();
        other[k] = value;
        assert_eq!(recall(&db, other)["observations"], json!([]));
    }
    let revision = json!({"observation_id":oid,"change":"Reduce contrast only"});
    cap(&db, "off");
    assert!(action(&db, "revise", revision.clone()).is_err());
    cap(&db, "feedback");
    let changed = action(&db, "revise", revision.clone()).unwrap();
    assert_eq!(changed["revised"], true);
    assert_eq!(action(&db, "revise", revision).unwrap(), changed);
    assert!(action(
        &db,
        "revise",
        json!({"observation_id":oid,"change":"overwrite"})
    )
    .is_err());
    assert!(action(
        &db,
        "observe",
        json!({"action":"remove","observation_id":oid})
    )
    .is_err());
    let stats = db.stats().unwrap();
    for k in ["sessions", "assets", "proposed", "confirmed"] {
        assert_eq!(stats[k], 0)
    }
    assert_eq!(stats["observations"], 1);
}
#[test]
fn evidence_needs_independent_drafts_exact_scope_and_approval() {
    let (_d, db) = db();
    cap(&db, "artifacts");
    let input = json!({"project":"x","artifact_type":"avatar","aspect":"contrast","user_reply":"First comment","artifact":{"text":"original"}});
    let a = action(&db, "observe", input.clone()).unwrap()["observation_id"].clone();
    assert!(action(
        &db,
        "revise",
        json!({"observation_id":a,"change":"no change","artifact":{"text":"original"}})
    )
    .is_err());
    action(
        &db,
        "revise",
        json!({"observation_id":a,"change":"lower contrast","artifact":{"text":"revised"}}),
    )
    .unwrap();
    let mut second = json!({"project":"x","artifact_type":"avatar","parent_id":a,"aspect":"contrast","user_reply":"Second comment","channel":"other"});
    assert!(action(&db, "observe", second.clone()).is_err());
    second["channel"] = json!("");
    let b = action(&db, "observe", second).unwrap()["observation_id"].clone();
    assert_eq!(
        detail(&db, &b)["asset_id"],
        detail(&db, &a)["revised_asset_id"]
    );
    let scope = json!({"project":"x","artifact_type":"avatar"});
    assert_eq!(
        action(&db, "distill", scope.clone()).unwrap()["items"],
        json!([])
    );
    let mut p = json!({"project":"x","artifact_type":"avatar","aspect":"contrast","rule":"Softer light","reason":"Compare drafts","observation_ids":[a,b]});
    assert!(action(&db, "taste_learn", p.clone()).is_err());
    let mut another = input;
    another["artifact"] = json!({"text":"separate"});
    let z = action(&db, "observe", another).unwrap()["observation_id"].clone();
    let cluster = action(&db, "distill", scope.clone()).unwrap();
    assert_eq!(cluster["items"][0]["observation_ids"], json!([z, b]));
    assert_eq!(cluster["items"][0]["count"], 2);
    p["observation_ids"] = json!([a, z]);
    p["project"] = json!("");
    assert!(action(&db, "taste_learn", p.clone()).is_err());
    p["project"] = json!("x");
    assert_eq!(db.stats().unwrap()["proposed"], 0);
    let id = action(&db, "taste_learn", p).unwrap()["preference_id"].clone();
    assert!(detail(&db, &id)["observation_ids"]
        .as_array()
        .unwrap()
        .contains(&a));
    assert_eq!(recall(&db, scope.clone())["preferences"], json!([]));
    assert!(action(&db, "taste_confirm", json!({"preference_id":id})).is_err());
    owner(&db, "taste_confirm", json!({"preference_id":id}));
    assert_eq!(recall(&db, scope)["preferences"][0]["rule"], "Softer light");
    assert_eq!(db.gc(true).unwrap()["unused"], 0);
    assert!(action(&db, "remove_observation", json!({"observation_id":z})).is_err());
    let del = |oid: &Value| {
        db.call(
            "feedback_manage",
            json!({"action":"remove","observation_id":oid}),
            &Access {
                allow_delete: true,
                ..Default::default()
            },
        )
    };
    assert!(del(&z).is_err());
    owner(&db, "taste_forget", json!({"preference_id":id}));
    assert!(del(&a).is_err());
    for x in [&b, &a, &z] {
        del(x).unwrap();
    }
    assert_eq!(db.gc(true).unwrap()["unused"], 3);
    db.doctor(true).unwrap();
}

#[test]
fn old_backups_upgrade_atomically_and_preserve_the_original() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("tastequay.sqlite3");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../src/schema.sql")).unwrap();
    db.execute_batch("INSERT INTO preferences(id,project,kind,aspect,rule,reason,exceptions,audience,channel,polarity,state,created,confirmed)
        VALUES('pref_v1','x','poster','color','Legacy','old','','','','prefer','confirmed','2026','2026');
        INSERT INTO pref_search(rowid,terms) VALUES(1,'legacy');").unwrap();
    drop(db);
    let out = tempdir().unwrap();
    let snap = out.path().join("old.sqlite3");
    backup(dir.path(), &snap).unwrap();
    let dest = tempdir().unwrap();
    restore(dest.path(), &snap).unwrap();
    let upgraded = Store::open(dest.path()).unwrap();
    assert_eq!(upgraded.stats().unwrap()["schema"], 2);
    assert_eq!(
        recall(
            &upgraded,
            json!({"project":"x","artifact_type":"poster","task":"Legacy"})
        )["preferences"][0]["rule"],
        "Legacy"
    );
    assert_eq!(
        Connection::open(&path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        1
    );
    cap(&upgraded, "feedback");
    action(
        &upgraded,
        "observe",
        json!({"project":"x","artifact_type":"poster","aspect":"color","user_reply":"More blue"}),
    )
    .unwrap();
    upgraded.doctor(true).unwrap();
    let v2 = out.path().join("new.sqlite3");
    backup(dest.path(), &v2).unwrap();
    let copy = tempdir().unwrap();
    restore(copy.path(), &v2).unwrap();
    assert_eq!(
        Store::open(copy.path()).unwrap().stats().unwrap(),
        upgraded.stats().unwrap()
    );
    let raw = Connection::open(&path).unwrap();
    raw.execute_batch("CREATE TABLE observations(old TEXT);")
        .unwrap();
    assert!(Store::open(dir.path()).is_err());
    assert_eq!(
        raw.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='capture_settings'",
            [],
            |r| r.get::<_, i32>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
            .unwrap(),
        1
    );
}
#[test]
fn simultaneous_retries_capture_once() {
    let (_d, db) = db();
    cap(&db, "feedback");
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    let jobs:Vec<_>=(0..8).map(|_|{
        let db=db.clone();let gate=barrier.clone();
        std::thread::spawn(move||{gate.wait();action(&db,"observe",json!({"project":"x","artifact_type":"poster","aspect":"color","user_reply":"More blue","event_id":"same"})).unwrap()})
    }).collect();
    let ids: Vec<_> = jobs.into_iter().map(|x| x.join().unwrap()).collect();
    assert!(ids.iter().all(|v| v == &ids[0]));
    assert_eq!(db.stats().unwrap()["observations"], 1);
}
#[test]
fn review_capture_is_transactional_and_not_retroactive() {
    let (_d, db) = db();
    let session=action(&db,"session_manage",json!({"action":"create","project":"x","artifact_type":"poster","title":"Demo","goal":"preview","channel":"shop"})).unwrap();
    for round in 1..=3 {
        action(&db,"candidate_submit",json!({"session_id":session["session_id"],"title":"Test","artifact":{"text":format!("draft {round}")},"round":round})).unwrap();
        let r = action(
            &db,
            "review_request",
            json!({"session_id":session["session_id"],"round":round}),
        )
        .unwrap();
        let mut vote = json!({"review_id":r["review_id"],"user_reply":"More blue","aspect":"","decision":"reject_all"});
        assert!(action(&db, "review_record", vote.clone()).is_err());
        assert_eq!(db.stats().unwrap()["pending"], 1);
        vote["aspect"] = json!("color");
        action(&db, "review_record", vote.clone()).unwrap();
        if round == 1 {
            cap(&db, "feedback");
        }
        action(&db, "review_record", vote).unwrap();
        assert_eq!(db.stats().unwrap()["observations"], round - 1);
    }
    let list = action(&db, "observations", json!({"project":"x"})).unwrap();
    assert_eq!(list["items"][0]["user_reply"], "More blue");
    assert_eq!(list["items"][0]["channel"], "shop");
    assert_eq!(
        action(
            &db,
            "distill",
            json!({"project":"x","artifact_type":"poster","channel":"shop"})
        )
        .unwrap()["items"],
        json!([])
    );
    db.doctor(true).unwrap();
}

#[test]
fn requested_observations_are_not_starved_by_reference_results() {
    let (_d, db) = db();
    cap(&db, "feedback");
    for i in 0..8 {
        action(&db,"collect",json!({"project":"x","artifact_type":"poster","title":format!("v{i}"),"artifact":{"text":"test"}})).unwrap();
    }
    let record=action(&db,"observe",json!({"project":"x","artifact_type":"poster","aspect":"opening","user_reply":"太像广告","hypothesis":"not-a-fact"})).unwrap();
    let mut q = json!({"project":"x","artifact_type":"poster","include_observations":true,"byte_budget":512});
    let small = recall(&db, q.clone());
    assert_eq!(
        small["observations"][0]["observation_id"],
        record["observation_id"]
    );
    assert_eq!(small["truncated"], true);
    assert!(small.to_string().len() <= 512);
    let pref=action(&db,"taste_learn",json!({"project":"x","artifact_type":"poster","aspect":"color","rule":"blue","reason":"test"})).unwrap();
    owner(
        &db,
        "taste_confirm",
        json!({"preference_id":pref["preference_id"]}),
    );
    for bytes in [512, 600, 700, 1024, 1536, 2048] {
        q["byte_budget"] = json!(bytes);
        let result = recall(&db, q.clone());
        assert!(result.to_string().len() <= bytes);
        assert_eq!(result["preferences"][0]["rule"], "blue");
        assert_eq!(result["observations"][0]["status"], "unconfirmed");
        assert!(!result.to_string().contains("not-a-fact"));
    }
    q["limit"] = json!(1);
    let tiny = recall(&db, q);
    assert_eq!(tiny["preferences"].as_array().unwrap().len(), 1);
    assert_eq!(tiny["truncated"], true);
}
