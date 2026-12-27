use serde_json::{json, Value};
use tastequay::{catalog, compact, mcp::Protocol, Access, Store};
use tempfile::tempdir;

fn client(db: &Store) -> Protocol {
    let mut p = Protocol::new(db.clone(), Access::default()).unwrap();
    let _=p.handle(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{"elicitation":{"form":{}}}}})).unwrap();
    p
}
fn request(p: &mut Protocol, name: &str, args: Value) -> Value {
    p.handle(json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap()
}
fn payload(r: &Value) -> Value {
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert!(r["result"].get("structuredContent").is_none());
    let s = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(s.len() <= compact::MAX, "{} bytes", s.len());
    serde_json::from_str(s).unwrap()
}
fn action(p: &mut Protocol, op: &str, args: Value) -> Value {
    payload(&request(p, "taste_action", json!({"op":op,"args":args})))
}
fn open(p: &mut Protocol, id: &Value, part: &str) -> Value {
    payload(&request(p, "taste_open", json!({"id":id,"part":part})))
}
#[test]
fn slim_catalog_and_contextual_signatures() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let list = compact::catalog();
    assert_eq!(list["tools"].as_array().unwrap().len(), 3);
    assert!(list.to_string().len() < catalog(false).to_string().len() / 4);
    for op in list["tools"][2]["inputSchema"]["properties"]["op"]["enum"]
        .as_array()
        .unwrap()
    {
        let help = payload(&request(&mut p, "taste_action", json!({"op":op})));
        assert_eq!(help["op"], *op);
        assert!(help["args"].as_str().unwrap().len() < 700);
    }
    assert_eq!(db.stats().unwrap()["sessions"], 0);
    let e = request(
        &mut p,
        "taste_action",
        json!({"op":"session_delete","args":{}}),
    );
    assert_eq!(e["result"]["isError"], true);
    assert_eq!(
        request(&mut p, "review_request", json!({}))["error"]["code"],
        -32602
    );
}
#[test]
fn recall_fits_and_never_dumps_reason_or_annotations() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let reason = "internal reason".repeat(60);
    for n in 0..20 {
        let proposed = action(
            &mut p,
            "taste_learn",
            json!({"project":"studio","artifact_type":"poster","aspect":format!("a{n}"),"reason":reason,
          "rule":format!("{}{}","蓝色标题".repeat(50),n),"exceptions":"holiday"}),
        );
        db.call(
            "taste_confirm",
            json!({"preference_id":proposed["preference_id"]}),
            &Access {
                owner: true,
                ..Default::default()
            },
        )
        .unwrap();
    }
    for budget in [512, 700, 1536, 2048] {
        let mut q = json!({"project":"studio","artifact_type":"poster","byte_budget":budget});
        let res = payload(&request(&mut p, "taste_recall", q.clone()));
        assert!(res.to_string().len() <= budget);
        assert_eq!(res["truncated"], true);
        assert!(!res.to_string().contains("internal reason"));
        if budget > 700 {
            let pref = &res["preferences"][0];
            assert_eq!(pref["partial"], true);
            assert_eq!(pref["has_exceptions"], true);
            let full = open(&mut p, &pref["preference_id"], "reason");
            assert_eq!(full["value"], reason);
        }
        q["if_unchanged"] = res["etag"].clone();
        let same = payload(&request(&mut p, "taste_recall", q));
        assert_eq!(same["unchanged"], true);
        assert!(same.to_string().len() < 70);
    }
}
#[test]
fn exact_unicode_and_control_char_paging() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let long = "中文\n🔥é\t\\\"\u{0001}".repeat(3200);
    let r = action(
        &mut p,
        "reference_manage",
        json!({"action":"add","project":"p","title":"doc","artifact_type":"article","artifact":{"text":long},"notes":"not needed"}),
    );
    assert!(r.get("notes").is_none());
    let mut offset = 0;
    let mut restored = String::new();
    loop {
        let v = payload(&request(
            &mut p,
            "taste_open",
            json!({"id":r["reference_id"],"part":"text","offset":offset}),
        ));
        restored.push_str(v["chunk"].as_str().unwrap());
        if let Some(n) = v["next"].as_u64() {
            assert!(n > offset);
            offset = n
        } else {
            break;
        }
    }
    assert_eq!(restored, long);
}
#[test]
fn image_is_explicit_and_repeated_preview_is_suppressed() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let rid = tastequay::demo::seed(&db, &Access::default()).unwrap()["review_id"].clone();
    let res = request(&mut p, "taste_open", json!({"id":rid}));
    assert_eq!(res["result"]["content"].as_array().unwrap().len(), 1);
    assert!(payload(&res).get("cards").is_none());
    let preview = request(&mut p, "taste_open", json!({"id":rid,"part":"preview"}));
    assert_eq!(preview["result"]["content"][1]["type"], "image");
    let view = payload(&preview);
    let again = request(
        &mut p,
        "taste_open",
        json!({"id":rid,"part":"preview","if_unchanged":view["etag"]}),
    );
    assert_eq!(payload(&again)["unchanged"], true);
    assert_eq!(again["result"]["content"].as_array().unwrap().len(), 1);
    let result = action(
        &mut p,
        "review_record",
        json!({"review_id":rid,"user_reply":"保留 A 的配色和 B 的标题","decision":"revise",
        "base_candidate":"b","preserve":[{"candidate_id":"A","mark":{"aspect":"配色"}}]}),
    );
    assert_eq!(result["base_candidate"], view["labels"]["B"]);
    let detail = open(&mut p, &rid, "result");
    assert_eq!(detail["preserve"][0]["candidate_id"], view["labels"]["A"]);
    let changed = payload(&request(
        &mut p,
        "taste_open",
        json!({"id":rid,"if_unchanged":payload(&res)["etag"]}),
    ));
    assert_eq!(changed["status"], "decided");
}
#[test]
fn approval_still_uses_native_form_in_compact_mode() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let proposed = action(
        &mut p,
        "taste_learn",
        json!({"project":"","artifact_type":"poster","aspect":"color","rule":"Navy","reason":"contrast"}),
    );
    let prompt = request(
        &mut p,
        "taste_action",
        json!({"op":"taste_confirm","args":{"preference_id":proposed["preference_id"]}}),
    );
    assert_eq!(prompt["method"], "elicitation/create");
    let r=p.handle(json!({"jsonrpc":"2.0","id":prompt["id"],"result":{"action":"accept","content":{"approve":true}}})).unwrap();
    assert_eq!(payload(&r)["status"], "confirmed");
}
#[test]
fn list_offsets_do_not_skip_ids_when_page_is_shortened() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let mut all = std::collections::HashSet::new();
    for i in 0..16 {
        let s = action(
            &mut p,
            "session_manage",
            json!({"action":"create","project":"品牌".repeat(36),"title":format!("{i}{}","企业".repeat(60)),"goal":"target","artifact_type":"poster"}),
        );
        all.insert(s["session_id"].clone());
    }
    let mut page = 0;
    loop {
        let result = action(
            &mut p,
            "session_manage",
            json!({"action":"list","offset":page}),
        );
        for s in result["items"].as_array().unwrap() {
            assert!(all.remove(&s["session_id"]))
        }
        if let Some(next) = result["next_offset"].as_u64() {
            assert!(next > page);
            page = next
        } else {
            break;
        }
    }
    assert!(all.is_empty())
}
#[test]
fn tiny_budget_keeps_an_addressable_rule_even_with_heavy_escaping() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let project = "新".repeat(80);
    let rule = "\u{0001}中".repeat(210);
    let proposed = action(
        &mut p,
        "taste_learn",
        json!({"project":project,"artifact_type":"poster","aspect":"中文".repeat(45),
          "reason":"only for this project","rule":rule,"exceptions":"临时海报除外"}),
    );
    db.call(
        "taste_confirm",
        json!({"preference_id":proposed["preference_id"]}),
        &Access {
            owner: true,
            ..Default::default()
        },
    )
    .unwrap();
    let small = payload(&request(
        &mut p,
        "taste_recall",
        json!({"project":project,"artifact_type":"poster","byte_budget":512}),
    ));
    assert!(small.to_string().len() <= 512);
    assert_eq!(small["truncated"], true);
    let item = &small["preferences"][0];
    assert_eq!(item["partial"], true);
    assert_eq!(item["preference_id"], proposed["preference_id"]);
    assert_eq!(open(&mut p, &item["preference_id"], "rule")["value"], rule);
    let bad = request(
        &mut p,
        "taste_recall",
        json!({"artifact_type":"poster","if_unchanged":1}),
    );
    assert_eq!(bad["result"]["isError"], true);
}

#[test]
fn resume_loads_one_summary_and_one_requested_part_across_clients() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut a = client(&db);
    let mut b = client(&db);
    let s = action(
        &mut a,
        "session_manage",
        json!({"action":"create","artifact_type":"text",
        "project":"sample","title":"复用","goal":"test","constraints":"long private constraints".repeat(80)}),
    );
    let sid = &s["session_id"];
    for text in ["何时交付？", "报价缺资料", "来试一下"] {
        action(
            &mut a,
            "candidate_submit",
            json!({"session_id":sid,"title":text,"round":1,"artifact":{"text":text}}),
        );
    }
    let r = action(
        &mut a,
        "review_request",
        json!({"session_id":sid,"round":1}),
    );
    let rid = &r["review_id"];
    let head = payload(&request(&mut b, "taste_open", json!({"id":sid})));
    assert_eq!(head["review_id"], *rid);
    assert_eq!(head["candidates"].as_array().unwrap().len(), 3);
    assert!(head.get("brief").is_none());
    let sheet = open(&mut b, rid, "preview");
    assert!(sheet["samples"]["B"].is_string());
    let mixed = json!({"review_id":rid,"base_candidate":"B","decision":"select",
        "preserve":[{"candidate_id":"A","mark":{"aspect":"opening"}}],"user_reply":"B 保留 A 的开头"});
    let bad = request(
        &mut b,
        "taste_action",
        json!({"op":"review_record","args":mixed}),
    );
    assert_eq!(bad["result"]["isError"], true);
    assert_eq!(db.stats().unwrap()["pending"], 1);
    let mut revise = mixed;
    revise["decision"] = json!("revise");
    revise["feedback"] = json!("放在开头！\n🔷".repeat(300));
    action(&mut b, "review_record", revise.clone());
    let next = payload(&request(
        &mut a,
        "taste_open",
        json!({"id":sid,"if_unchanged":head["etag"]}),
    ));
    assert_eq!(next["round"], 2);
    assert_eq!(next["previous_review_id"], *rid);
    assert_eq!(next["candidates"], json!([]));
    assert!(!next.to_string().contains("放在开头"));
    assert_eq!(db.stats().unwrap()["proposed"], 0);
    assert_eq!(db.stats().unwrap()["confirmed"], 0);
    let mut offset = 0;
    let mut body = String::new();
    loop {
        let part = payload(&request(
            &mut a,
            "taste_open",
            json!({"id":sid,"part":"previous_result","offset":offset}),
        ));
        assert_eq!(part["encoding"], "json");
        body.push_str(part["chunk"].as_str().unwrap());
        let Some(n) = part["next"].as_u64() else {
            break;
        };
        assert!(n > offset);
        offset = n;
    }
    let complete: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(complete["feedback"], revise["feedback"]);
    assert_eq!(complete["base_candidate"], sheet["labels"]["B"]);
    assert_eq!(
        complete["preserve"][0]["candidate_id"],
        sheet["labels"]["A"]
    );
}

#[test]
fn compact_cli_does_not_print_base64_or_grant_extra_permissions() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let r = tastequay::demo::seed(&db, &Access::default()).unwrap();
    let call = |name: &str, args: Value| {
        std::process::Command::new(env!("CARGO_BIN_EXE_tastequay"))
            .arg("--home")
            .arg(d.path())
            .args(["call", "--compact", name])
            .arg(args.to_string())
            .output()
            .unwrap()
    };
    let result = call("taste_open", json!({"id":r["review_id"],"part":"preview"}));
    assert!(result.status.success());
    assert!(result.stdout.len() <= compact::MAX + 2);
    let view: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(view["preview_available"], true);
    assert_eq!(view["labels"], r["labels"]);
    assert!(view.get("image").is_none());
    assert!(
        !call("session_delete", json!({"session_id":r["session_id"]}))
            .status
            .success()
    );
    assert!(!call(
        "taste_action",
        json!({"op":"session_delete","args":{"session_id":r["session_id"]}})
    )
    .status
    .success());
    assert_eq!(db.stats().unwrap()["sessions"], 1);
}
