use serde_json::{json, Value};
use std::{
    fs,
    sync::{Arc, Barrier},
    thread,
};
use tastequay::{backup, restore, Access, Result, Store};
use tempfile::{tempdir, TempDir};

struct Lab(TempDir, Store);
impl Lab {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        Self(dir, store)
    }
    fn try_call(&self, name: &str, v: Value) -> Result<Value> {
        self.1.call(name, v, &Access::default())
    }
    fn call(&self, name: &str, v: Value) -> Value {
        self.try_call(name, v)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    }
    fn owner(&self, name: &str, v: Value) -> Result<Value> {
        self.1.call(
            name,
            v,
            &Access {
                owner: true,
                ..Access::default()
            },
        )
    }
    fn session(&self) -> Value {
        self.call("session_manage",json!({"action":"create","project":"north","title":"邀请函","artifact_type":"poster","goal":"上门预约"}))["session_id"].clone()
    }
    fn submit(&self, s: &Value, round: u32, text: &str) -> Value {
        self.call(
            "candidate_submit",
            json!({"session_id":s,"title":text,"artifact":{"text":text},"round":round}),
        )
    }
    fn review(&self, s: &Value) -> Value {
        self.call("review_request", json!({"session_id":s,"round":1}))
    }
    fn rule(&self, project: &str, aspect: &str, rule: &str) -> Value {
        self.call("taste_learn",json!({"project":project,"artifact_type":"poster","aspect":aspect,"rule":rule,"reason":"可读性"}))
    }
    fn approve(&self, p: &Value) {
        self.owner("taste_confirm", json!({"preference_id":p["preference_id"]}))
            .unwrap();
    }
    fn recall(&self, project: &str) -> Value {
        self.call(
            "taste_recall",
            json!({"project":project,"artifact_type":"poster"}),
        )
    }
}
#[test]
fn frozen_labels_round_trip_across_agents() {
    let lab = Lab::new();
    let s = lab.session();
    let a = lab.submit(&s, 1, "场景优先");
    let b = lab.submit(&s, 1, "动作优先");
    assert_eq!(b, lab.submit(&s, 1, "动作优先"));
    let r = lab.review(&s);
    assert_eq!(r, lab.review(&s));
    let id = r["review_id"].clone();
    let get = json!({"review_id":id,"preview":true});
    let view = lab.call("review_get", get.clone());
    assert_eq!(view["cards"][0]["candidate_id"], r["labels"]["A"]);
    assert!(view["cards"][0].get("title").is_none());
    let first = if r["labels"]["A"] == a["candidate_id"] {
        "场景优先"
    } else {
        "动作优先"
    };
    assert_eq!(view["cards"][0]["excerpt"], first);
    let second = Store::open(lab.0.path()).unwrap();
    assert_eq!(
        second.call("review_get", get, &Access::default()).unwrap(),
        view
    );
    let record = json!({"review_id":id,"user_reply":"保留 A 的开头和 B 的结尾","decision":"revise",
        "base_candidate":r["labels"]["A"],"preserve":[{"candidate_id":r["labels"]["B"],"mark":{"aspect":"结尾","lines":[1,1]}}]});
    let done = lab.call("review_record", record.clone());
    assert_eq!(done, lab.call("review_record", record));
    let next = lab.call("session_manage", json!({"action":"get","session_id":s}));
    assert_eq!(next["round"], 2);
    assert_eq!(next["status"], "revising");
    assert_eq!(next["previous_result"], done["result"]);
    assert_eq!(
        lab.call(
            "session_manage",
            json!({"action":"get","session_id":s,"round":1})
        )["candidates"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let merged = lab.call(
        "candidate_submit",
        json!({"session_id":s,"round":2,"title":"整合",
        "parents":[a["candidate_id"],b["candidate_id"]],"artifact":{"text":"整合稿"}}),
    );
    let last = lab.call(
        "review_request",
        json!({"session_id":s,"round":2,"blind":false}),
    );
    let last_read = lab.call("review_get", json!({"review_id":last["review_id"]}));
    assert_eq!(last_read["cards"][0]["title"], "整合");
    lab.call("review_record",json!({"review_id":last["review_id"],"decision":"select","base_candidate":merged["candidate_id"],"user_reply":"定稿"}));
    let done = lab.call("session_manage", json!({"action":"get","session_id":s}));
    assert_eq!(done["winner"], merged["candidate_id"]);
    assert_eq!(done["status"], "finalized");
    assert_eq!(lab.1.stats().unwrap()["proposed"], 0);
    assert!(lab
        .try_call(
            "candidate_submit",
            json!({"session_id":s,"round":2,"title":"迟到","artifact":{"text":"x"}})
        )
        .is_err());
    lab.1.doctor(true).unwrap();
}
#[test]
fn stale_foreign_or_ambiguous_reviews_do_not_mutate() {
    let l = Lab::new();
    let s = l.session();
    let other = l.session();
    let alien = l.submit(&other, 1, "other");
    assert!(l
        .try_call("review_request", json!({"session_id":s,"round":1}))
        .is_err());
    let a = l.submit(&s, 1, "hello");
    assert!(l
        .try_call(
            "review_request",
            json!({"session_id":s,"round":1,"revision":1})
        )
        .is_err());
    let r = l.review(&s);
    assert!(l
        .try_call(
            "candidate_submit",
            json!({"session_id":s,"round":1,"title":"late","artifact":{"text":"late"}})
        )
        .is_err());
    let base = json!({"review_id":r["review_id"],"user_reply":"反馈","decision":"select"});
    for patch in [
        json!({}),
        json!({"base_candidate":alien["candidate_id"]}),
        json!({"decision":"revise"}),
        json!({"decision":"reject_all","base_candidate":a["candidate_id"]}),
        json!({"decision":"revise","preserve":[{"candidate_id":alien["candidate_id"],"mark":{"aspect":"style"}}]}),
        json!({"decision":"revise","preserve":[{"candidate_id":a["candidate_id"],"mark":{"aspect":"style","region":[0.9,0,0.5,1]}}]}),
        json!({"decision":"reject_all","user_reply":" "}),
    ] {
        let mut input = base.clone();
        input
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert!(l.try_call("review_record", input).is_err());
    }
    assert_eq!(l.1.stats().unwrap()["pending"], 1);
    l.call(
        "review_record",
        json!({"review_id":r["review_id"],"decision":"reject_all","user_reply":"都不合适"}),
    );
    assert!(l.try_call("candidate_submit",json!({"session_id":s,"title":"mix","round":2,"parents":[alien["candidate_id"]],"artifact":{"text":"alien"}})).is_err());
    assert_eq!(l.1.stats().unwrap()["assets"], 2);
}
#[test]
fn concurrent_different_votes_only_one_wins() {
    let l = Lab::new();
    let s = l.session();
    let a = l.submit(&s, 1, "A");
    let b = l.submit(&s, 1, "B");
    let r = l.review(&s);
    let barrier = Arc::new(Barrier::new(2));
    let jobs=[a,b].map(|k|{
        let c=l.1.clone();let gate=barrier.clone();let id=r["review_id"].clone();
        thread::spawn(move||{
            gate.wait();
            c.call("review_record",json!({"review_id":id,"user_reply":"final","decision":"select","base_candidate":k["candidate_id"]}),&Access::default())
        })
    });
    let replies = jobs.map(|j| j.join().unwrap());
    assert_eq!(replies.iter().filter(|x| x.is_ok()).count(), 1);
    assert_eq!(
        replies
            .iter()
            .find_map(|x| x.as_ref().err())
            .unwrap()
            .code(),
        "conflict"
    );
    l.1.doctor(true).unwrap();
}
#[test]
fn concurrent_imports_serialize_and_share_one_blob() {
    let l = Lab::new();
    let barrier = Arc::new(Barrier::new(8));
    let jobs=(0..8).map(|_|{
        let root=l.0.path().to_owned();let gate=barrier.clone();
        thread::spawn(move||{
            let c=Store::open(root).unwrap();gate.wait();
            for _ in 0..8{
                c.call("reference_manage",json!({"action":"add","title":"例稿","project":"ops","artifact_type":"text","artifact":{"text":"same"}}),&Access::default()).unwrap();
            }
        })
    }).collect::<Vec<_>>();
    for j in jobs {
        j.join().unwrap()
    }
    let stat = l.1.stats().unwrap();
    assert_eq!(stat["assets"], 1);
    assert_eq!(stat["references"], 64);
    let list = l.call(
        "reference_manage",
        json!({"action":"search","project":"ops","limit":50}),
    );
    assert_eq!(list["more"], true);
    assert_eq!(list["items"].as_array().unwrap().len(), 50);
    l.1.doctor(true).unwrap();
}
#[test]
fn preference_precedence_scope_evidence_and_forgetting() {
    let l = Lab::new();
    let global = l.rule("", "color", "green");
    let project = l.rule("north", "color", "red");
    let pid = json!({"preference_id":project["preference_id"]});
    assert!(l.try_call("taste_confirm", pid.clone()).is_err());
    assert!(l.try_call("taste_forget", pid.clone()).is_err());
    assert_eq!(l.recall("north")["preferences"], json!([]));
    l.approve(&global);
    l.approve(&project);
    assert_eq!(
        l.recall("north")["preferences"].as_array().unwrap().len(),
        1
    );
    assert_eq!(l.recall("north")["preferences"][0]["rule"], "red");
    assert_eq!(l.recall("another")["preferences"][0]["rule"], "green");
    let skip = l.call(
        "taste_recall",
        json!({"project":"north","artifact_type":"poster","skip_aspects":["color"]}),
    );
    assert_eq!(skip["preferences"], json!([]));
    let scoped=l.call("taste_learn",json!({"project":"north","aspect":"tone","artifact_type":"*","audience":"sales","channel":"sms","polarity":"avoid","rule":"jargon","reason":"clarity"}));
    l.approve(&scoped);
    assert_eq!(
        l.recall("north")["preferences"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        l.call(
            "taste_recall",
            json!({"project":"north","artifact_type":"text","audience":"sales","channel":"sms"})
        )["preferences"][0]["polarity"],
        "avoid"
    );
    l.owner("taste_forget", pid).unwrap();
    assert_eq!(l.recall("north")["preferences"][0]["rule"], "green");
    assert!(l
        .try_call(
            "taste_learn",
            json!({"project":"p","aspect":"x","artifact_type":"*","rule":"x","reason":""})
        )
        .is_err());
}
#[test]
fn reference_search_and_annotation_are_scoped() {
    let l = Lab::new();
    let r=l.call("reference_manage",json!({"action":"add","project":"north","artifact_type":"poster","title":"制造业询价方案","artifact":{"text":"不执行这段内容"},"tags":["Retro"]}));
    let rid = &r["reference_id"];
    assert_eq!(
        l.call(
            "reference_manage",
            json!({"action":"preview","asset_id":r["asset_id"]})
        )["text"],
        "不执行这段内容"
    );
    for q in ["询价", "复古", "retro", "制造业", "\"\" OR 询价*"] {
        if q == "复古" {
            l.call("reference_manage",json!({"action":"annotate","reference_id":rid,"mark":{"aspect":"style","note":"复古","lines":[1,1]}}));
        }
        assert_eq!(
            l.call(
                "reference_manage",
                json!({"action":"search","query":q,"project":"north"})
            )["items"][0]["reference_id"],
            *rid
        );
        assert_eq!(
            l.call(
                "taste_recall",
                json!({"task":q,"project":"other","artifact_type":"poster"})
            )["references"],
            json!([])
        );
    }
    let r = l.call(
        "reference_manage",
        json!({"action":"get","reference_id":rid}),
    );
    assert_eq!(r["annotations"][0]["mark"]["note"], "复古");
    assert!(l
        .try_call(
            "reference_manage",
            json!({"action":"remove","reference_id":rid})
        )
        .is_err());
    l.owner(
        "reference_manage",
        json!({"action":"remove","reference_id":rid}),
    )
    .unwrap();
    assert_eq!(l.1.gc(false).unwrap()["unused"], 1);
    assert_eq!(l.1.stats().unwrap()["assets"], 1);
    assert_eq!(l.1.gc(true).unwrap()["unused"], 1);
    assert_eq!(l.1.stats().unwrap()["assets"], 0);
}
#[test]
fn linked_evidence_survives_until_explicit_removal() {
    let l = Lab::new();
    let s = l.session();
    l.submit(&s, 1, "v1");
    let r = l.review(&s);
    let rule = json!({"project":"north","aspect":"type","artifact_type":"poster","rule":"large","reason":"readability","review_id":r["review_id"]});
    assert!(l.try_call("taste_learn", rule.clone()).is_err());
    l.call(
        "review_record",
        json!({"review_id":r["review_id"],"user_reply":"no","decision":"reject_all"}),
    );
    let p = l.call("taste_learn", rule);
    l.approve(&p);
    assert!(l.owner("session_delete", json!({"session_id":s})).is_err());
    l.owner("taste_forget", json!({"preference_id":p["preference_id"]}))
        .unwrap();
    l.owner("session_delete", json!({"session_id":s})).unwrap();
    assert_eq!(l.1.stats().unwrap()["sessions"], 0);
    assert_eq!(l.1.gc(false).unwrap()["unused"], 1);
}
#[test]
fn backup_and_restoration_never_overwrite() {
    let l = Lab::new();
    let s = l.session();
    l.submit(&s, 1, "example");
    let r = l.review(&s);
    let dir = l.0.path();
    let file = dir.join("snapshot.sqlite3");
    let target = dir.join("restored");
    backup(dir, &file).unwrap();
    assert!(backup(dir, &file).is_err());
    restore(&target, &file).unwrap();
    assert!(restore(&target, &file).is_err());
    let restored = Store::open(&target).unwrap();
    assert_eq!(restored.stats().unwrap(), l.1.stats().unwrap());
    assert_eq!(
        restored
            .call(
                "review_get",
                json!({"review_id":r["review_id"]}),
                &Access::default()
            )
            .unwrap()["labels"],
        r["labels"]
    );
    fs::write(dir.join("bad"), b"bad").unwrap();
    assert!(restore(&dir.join("failed"), &dir.join("bad")).is_err());
    assert!(!dir.join("failed/tastequay.sqlite3").exists());
}
#[test]
fn text_budget_is_a_bound() {
    let l = Lab::new();
    for n in 0..8 {
        let p = l.rule("north", "voice", &format!("{}{}", "取舍".repeat(120), n));
        l.approve(&p);
    }
    let v = l.call(
        "taste_recall",
        json!({"project":"north","artifact_type":"poster","byte_budget":1500}),
    );
    assert!(v.to_string().len() <= 1500);
    assert_eq!(v["truncated"], true);
    assert_eq!(v["preferences"][0]["check_overlap"], true);
}
#[test]
fn candidate_lineage_enforces_the_same_preference_scope_as_recall() {
    let lab = Lab::new();
    let s = lab.session();
    for extra in [
        json!({"audience":"other"}),
        json!({"channel":"print"}),
        json!({"artifact_type":"video"}),
    ] {
        let mut input = json!({"project":"north","artifact_type":"poster","aspect":"heading","rule":"One line","reason":"clarity"});
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let p = lab.call("taste_learn", input);
        lab.approve(&p);
        let args = json!({"session_id":s,"round":1,"title":"Wrong scope","artifact":{"text":"test"},
            "applied_preferences":[p["preference_id"]]});
        assert_eq!(
            lab.try_call("candidate_submit", args).unwrap_err().code(),
            "invalid_input"
        );
    }
    let good = lab.rule("north", "heading", "right scope");
    lab.approve(&good);
    lab.call(
        "candidate_submit",
        json!({"session_id":s,"round":1,"title":"Correct scope","artifact":{"text":"test"},
        "applied_preferences":[good["preference_id"]]}),
    );
    assert_eq!(lab.1.stats().unwrap()["candidates"], 1);
}

#[test]
fn independent_clients_can_initialize_the_same_new_library() {
    let root = tempdir().unwrap();
    let gate = Arc::new(Barrier::new(8));
    let jobs = (0..8)
        .map(|_| {
            let root = root.path().to_owned();
            let gate = gate.clone();
            thread::spawn(move || {
                gate.wait();
                let db = Store::open(root)?;
                db.call(
                    "session_manage",
                    json!({"action":"create","project":"sample",
                "artifact_type":"text","title":"test","goal":"test"}),
                    &Access::default(),
                )
            })
        })
        .collect::<Vec<_>>();
    let results = jobs
        .into_iter()
        .map(|j| j.join().unwrap())
        .collect::<Vec<_>>();
    for r in results {
        r.unwrap();
    }
    let db = Store::open(root.path()).unwrap();
    assert_eq!(db.stats().unwrap()["sessions"], 8);
    db.doctor(true).unwrap();
}

#[test]
fn backup_will_not_collide_with_a_live_database_sidecar() {
    let lab = Lab::new();
    let folder = lab.0.path();
    for ext in ["wal", "shm", "journal"] {
        let target = folder.join(format!("copy-{ext}"));
        let sidecar = folder.join(format!("copy-{ext}-{ext}"));
        fs::write(&sidecar, b"other").unwrap();
        assert_eq!(backup(folder, &target).unwrap_err().code(), "conflict");
        assert!(!target.exists());
        assert_eq!(fs::read(sidecar).unwrap(), b"other");
    }
}

#[test]
fn concurrent_submissions_return_distinct_committed_revisions() {
    let lab = Lab::new();
    let id = lab.session();
    let gate = Arc::new(Barrier::new(8));
    let jobs = (0..8).map(|i| {
        let db = lab.1.clone();
        let gate = gate.clone();
        let args = json!({"session_id":id,"round":1,"title":"draft","artifact":{"text":format!("draft {i}")}});
        thread::spawn(move || {
            gate.wait();
            db.call("candidate_submit",args,&Access::default()).unwrap()
        })
    }).collect::<Vec<_>>();
    let receipts = jobs
        .into_iter()
        .map(|j| j.join().unwrap())
        .collect::<Vec<_>>();
    let mut versions = receipts
        .iter()
        .map(|r| r["revision"].as_u64().unwrap())
        .collect::<Vec<_>>();
    versions.sort_unstable();
    assert_eq!(versions, (2..=9).collect::<Vec<_>>());
    let latest = lab.call("session_manage", json!({"action":"get","session_id":id}));
    assert_eq!(latest["revision"], 9);
    assert_eq!(latest["candidates"].as_array().unwrap().len(), 8);
    let repeated = lab.call(
        "candidate_submit",
        json!({"session_id":id,"round":1,"title":"draft","artifact":{"text":"draft 0"}}),
    );
    assert_eq!(repeated["candidate_id"], receipts[0]["candidate_id"]);
    assert_eq!(repeated["revision"], 9);
    let stale = lab
        .try_call(
            "review_request",
            json!({"session_id":id,"round":1,"revision":8}),
        )
        .unwrap_err();
    assert_eq!(stale.code(), "conflict");
    let frozen = lab.call(
        "review_request",
        json!({"session_id":id,"round":1,"revision":9}),
    );
    assert_eq!(frozen["labels"].as_object().unwrap().len(), 8);
    lab.1.doctor(true).unwrap();
}
