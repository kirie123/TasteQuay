use rusqlite::Connection;
use serde_json::{json, Value};
use std::fs;
use tastequay::{Access, Result, Store};
use tempfile::tempdir;
fn owner(db: &Store, op: &str, args: Value) -> Value {
    db.call(
        op,
        args,
        &Access {
            owner: true,
            ..Default::default()
        },
    )
    .unwrap()
}
fn ask(db: &Store, op: &str, args: Value) -> Result<Value> {
    db.call_compact(
        "taste_action",
        json!({"op":op,"args":args}),
        &Access::default(),
    )
}
fn rules(db: &Store, project: &str, kind: &str) -> Value {
    let q = json!({"project":project,"artifact_type":kind});
    let out = db
        .call_compact("taste_recall", q, &Access::default())
        .unwrap();
    out["preferences"].clone()
}
fn rule(db: &Store, project: &str, kind: &str, text: &str) -> Value {
    let r=ask(db,"taste_learn",json!({"project":project,"artifact_type":kind,"rule":text,"reason":"private context","aspect":"type"})).unwrap();
    owner(
        db,
        "taste_confirm",
        json!({"preference_id":r["preference_id"]}),
    )["preference_id"]
        .clone()
}
#[test]
fn hierarchy_keeps_personal_and_project_rules_distinct() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    rule(&db, "", "*", "personal");
    rule(&db, "", "web/*", "all pages");
    rule(&db, "", "web/home", "home page");
    rule(&db, "docs", "*", "local");
    let family = rule(&db, "docs", "web/*", "docs pages");
    rule(&db, "docs", "web/home", "docs home");
    for (project, kind, want) in [
        ("docs", "web/home", "docs home"),
        ("docs", "web/page", "docs pages"),
        ("docs", "mobile", "local"),
        ("other", "web/home", "home page"),
        ("other", "web/store", "all pages"),
        ("other", "web", "personal"),
        ("", "webish/page", "personal"),
    ] {
        let prefs = rules(&db, project, kind);
        assert_eq!(prefs.as_array().unwrap().len(), 1);
        assert_eq!(prefs[0]["rule"], want);
    }
    let s=ask(&db,"session_manage",json!({"action":"create","project":"docs","artifact_type":"web/page","title":"sample","goal":"preview"})).unwrap();
    ask(&db,"candidate_submit",json!({"session_id":s["session_id"],"round":1,"title":"draft","artifact":{"text":"headline"},"applied_preferences":[family]})).unwrap();
    ask(
        &db,
        "collect",
        json!({"title":"ref","artifact":{"text":"sample"},"artifact_type":"web/*","project":""}),
    )
    .unwrap();
    for (kind, n) in [("web/page", 1), ("webother/page", 0)] {
        let refs = ask(
            &db,
            "reference_manage",
            json!({"action":"search","artifact_type":kind,"project":"docs"}),
        )
        .unwrap();
        assert_eq!(refs["items"].as_array().unwrap().len(), n);
    }
}
#[test]
fn replacement_requires_confirmation_and_checks_concurrent_changes() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let original = rule(&db, "x", "poster", "small");
    let make = |project: &str, text: &str| {
        ask(
            &db,
            "taste_learn",
            json!({"project":project,"artifact_type":"poster","aspect":"type","rule":text,
        "reason":"test","supersedes":original}),
        )
    };
    assert!(make("elsewhere", "no").is_err());
    let a = make("x", "medium").unwrap()["preference_id"].clone();
    let b = make("x", "large").unwrap()["preference_id"].clone();
    assert_eq!(rules(&db, "x", "poster")[0]["rule"], "small");
    owner(&db, "taste_confirm", json!({"preference_id":a}));
    let access = Access {
        owner: true,
        ..Default::default()
    };
    for id in [&b, &original] {
        assert!(db
            .call("taste_confirm", json!({"preference_id":id}), &access)
            .is_err());
    }
    assert_eq!(rules(&db, "x", "poster")[0]["rule"], "medium");
    let retired = ask(&db, "taste_list", json!({"project":"x","state":"retired"})).unwrap();
    assert_eq!(retired["items"][0]["retired_by"], a);
    assert_eq!(db.stats().unwrap()["confirmed"], 1);
    owner(&db, "taste_forget", json!({"preference_id":a}));
    assert_eq!(rules(&db, "x", "poster"), json!([]));
    assert_eq!(db.stats().unwrap()["retired"], 1);
    db.doctor(true).unwrap();
}
#[test]
fn expiration_applies_to_confirmation_lists_search_and_lineage() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let propose = |date: &str| {
        ask(
            &db,
            "taste_learn",
            json!({"project":"x","artifact_type":"poster","valid_until":date,"aspect":"type","rule":"short","reason":"one month"}),
        )
    };
    for v in ["2001-01-01", "2026-02-31", "tomorrow"] {
        assert!(propose(v).is_err());
    }
    let pref = propose("2999-01-01").unwrap()["preference_id"].clone();
    owner(&db, "taste_confirm", json!({"preference_id":pref}));
    assert_eq!(rules(&db, "x", "poster")[0]["valid_until"], "2999-01-01");
    let raw = Connection::open(d.path().join("tastequay.sqlite3")).unwrap();
    raw.execute("UPDATE preferences SET valid_until='2000-12-31'", [])
        .unwrap();
    assert_eq!(rules(&db, "x", "poster"), json!([]));
    assert_eq!(
        ask(&db, "taste_list", json!({"state":"expired"})).unwrap()["items"][0]["preference_id"],
        pref
    );
    assert_eq!(
        ask(&db, "taste_list", json!({"state":"confirmed"})).unwrap()["items"],
        json!([])
    );
    let s=ask(&db,"session_manage",json!({"action":"create","project":"x","artifact_type":"poster","title":"sample","goal":"preview"})).unwrap();
    assert!(ask(&db,"candidate_submit",json!({"session_id":s["session_id"],"round":1,"title":"draft","artifact":{"text":"v1"},"applied_preferences":[pref]})).is_err());
    db.doctor(true).unwrap();
}
#[test]
fn partial_collection_and_similarity_are_local_scoped_and_bounded() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let add = |project: &str, name: &str, model: &str, v: Value| {
        ask(
            &db,
            "collect",
            json!({
        "project":project,"artifact_type":"poster","title":name,"artifact":{"text":"same bytes"},
        "embedding":{"model":model,"values":v},"mark":{"aspect":"title","note":"留白","lines":[1,1]}}),
        )
    };
    for v in [json!([0, 0]), json!([1]), json!(vec![0.1; 4097])] {
        assert!(add("x", "bad", "v1", v).is_err());
    }
    assert_eq!(db.stats().unwrap()["assets"], 0);
    let base = add("x", "base", "v1", json!([1., 0.])).unwrap();
    assert_eq!(base["annotation_count"], 1);
    assert!(!base.to_string().contains("values"));
    add("y", "outside", "v1", json!([1, 0])).unwrap();
    add("x", "wrong model", "v2", json!([1, 0])).unwrap();
    add("x", "wrong size", "v1", json!([1, 0, 0])).unwrap();
    add("x", "third", "v1", json!([-3, 0])).unwrap();
    add("", "second", "v1", json!([0, 2])).unwrap();
    add("x", "first", "v1", json!([4, 3])).unwrap();
    let mut q = json!({"action":"similar","project":"x","artifact_type":"poster","reference_id":base["reference_id"],"limit":2});
    let out = ask(&db, "reference_manage", q.clone()).unwrap();
    assert_eq!(out["items"][0]["title"], "first");
    assert!((out["items"][0]["score"].as_f64().unwrap() - 0.8).abs() < 1e-6);
    assert_eq!(out["items"][1]["title"], "second");
    assert_eq!(out["next_offset"], 2);
    q["offset"] = json!(2);
    let rest = ask(&db, "reference_manage", q.clone()).unwrap();
    assert_eq!(rest["items"].as_array().unwrap().len(), 1);
    assert_eq!(rest["items"][0]["title"], "third");
    q["project"] = json!("y");
    assert!(ask(&db, "reference_manage", q).is_err());
    let semantic=ask(&db,"reference_manage",json!({"action":"similar","project":"x","artifact_type":"poster","embedding":{"model":"v1","values":[1,0]}})).unwrap();
    assert_eq!(semantic["items"][0]["title"], "base");
    let filter = ask(
        &db,
        "reference_manage",
        json!({"action":"search","project":"x","query":"留白","limit":1}),
    )
    .unwrap();
    assert_eq!(filter["items"][0]["annotation_count"], 1);
    assert_eq!(db.stats().unwrap()["assets"], 1);
    assert_eq!(db.stats().unwrap()["embeddings"], 7);
    owner(
        &db,
        "reference_manage",
        json!({"action":"remove","reference_id":base["reference_id"]}),
    );
    assert_eq!(db.stats().unwrap()["embeddings"], 6);
    db.doctor(true).unwrap();
}
#[test]
fn portable_packs_exclude_raw_evidence_and_never_auto_approve() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let path = d.path().join("style.json");
    rule(&db, "private", "poster", "typography");
    rule(&db, "other", "poster", "elsewhere");
    ask(&db,"taste_learn",json!({"project":"private","artifact_type":"poster","aspect":"color","rule":"pending","reason":"test"})).unwrap();
    db.export_style("private", &path).unwrap();
    assert!(db.export_style("private", &path).is_err());
    let s = fs::read_to_string(&path).unwrap();
    for fragment in ["private", "elsewhere", "pending", "pref_", "confirmed"] {
        assert!(!s.contains(fragment));
    }
    let r = db.import_style("target", &path).unwrap();
    assert_eq!(r["proposed"].as_array().unwrap().len(), 1);
    assert_eq!(db.import_style("target", &path).unwrap()["duplicates"], 1);
    assert_eq!(rules(&db, "target", "poster"), json!([]));
    let mut v: Value = serde_json::from_str(&s).unwrap();
    let mut bad = v["rules"][0].clone();
    bad["rule"] = json!("");
    v["rules"].as_array_mut().unwrap().push(bad);
    fs::write(&path, v.to_string()).unwrap();
    assert!(db.import_style("rollback", &path).is_err());
    assert_eq!(
        ask(&db, "taste_list", json!({"project":"rollback"})).unwrap()["items"],
        json!([])
    );
    v["rules"][1]["status"] = json!("confirmed");
    fs::write(&path, v.to_string()).unwrap();
    assert!(db.import_style("rollback", &path).is_err());
}
