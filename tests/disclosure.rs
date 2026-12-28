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
    assert_eq!(item["has_exceptions"], true);
    assert!(item.get("check_overlap").is_none());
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

fn confirmed(db: &Store, p: &mut Protocol, args: Value) -> Value {
    let proposed = action(p, "taste_learn", args);
    db.call(
        "taste_confirm",
        json!({"preference_id":proposed["preference_id"]}),
        &Access {
            owner: true,
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn compact_pointers_preserve_query_warnings_at_the_byte_boundary() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let scope = json!({"project":"样稿室","artifact_type":"poster","audience":"销售负责人","channel":"企业微信"});
    for (title, text) in [
        ("只用问句", "围绕现场记录组织例子。"),
        ("只用陈述句", "🧭\"内容\\\n\u{0001}"),
    ] {
        let mut rule = scope.clone();
        rule["aspect"] = json!("页标题");
        rule["rule"] = json!(format!("{title}{}", text.repeat(18)));
        rule["exceptions"] = json!("引用时保留原文");
        rule["reason"] = json!("测试同层规则");
        confirmed(&db, &mut p, rule);
    }

    let mut q = scope;
    let mut saw_bare_pointer = false;
    for budget in 512..=compact::MAX {
        q["byte_budget"] = json!(budget);
        let page = payload(&request(&mut p, "taste_recall", q.clone()));
        assert!(page.to_string().len() <= budget);
        let items = page["preferences"].as_array().unwrap();
        assert!(!items.is_empty());
        if budget == 512 {
            assert_eq!(page["truncated"], true);
            assert_eq!(items.len(), 2);
        }
        if budget >= 1536 {
            assert_eq!(items.len(), 2);
        }
        for item in items {
            saw_bare_pointer |= item.get("aspect").is_none();
            assert!(item["preference_id"].is_string());
            assert_eq!(item["partial"], true);
            assert_eq!(item["check_overlap"], true, "{page}");
            assert_eq!(item["has_exceptions"], true, "{page}");
            assert_eq!(item["polarity"], "prefer");
            if budget == 512 {
                assert_eq!(
                    open(&mut p, &item["preference_id"], "exceptions")["value"],
                    "引用时保留原文"
                );
            }
        }
    }
    assert!(
        saw_bare_pointer,
        "exercise the tightest fallback without a label"
    );
    q["byte_budget"] = json!(512);
    q["limit"] = json!(1);
    let first = payload(&request(&mut p, "taste_recall", q.clone()));
    assert_eq!(first["preferences"][0]["check_overlap"], true);
    q["if_unchanged"] = first["etag"].clone();
    assert_eq!(
        payload(&request(&mut p, "taste_recall", q.clone()))["unchanged"],
        true
    );
    q["skip_aspects"] = json!(["页标题"]);
    let other = payload(&request(&mut p, "taste_recall", q));
    assert_eq!(other["preferences"], json!([]));
    assert_ne!(other["etag"], first["etag"]);
}

#[test]
fn empty_recall_explains_scope_without_disclosing_content() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let mut q = json!({"project":"studio","artifact_type":"avatar","channel":"profile","task":"头像","byte_budget":512});
    let get = |p: &mut Protocol, q: &Value| {
        let v = payload(&request(p, "taste_recall", q.clone()));
        assert!(v.to_string().len() <= 512);
        assert!(!v.to_string().contains("PRIVATE"));
        v
    };
    let empty = get(&mut p, &q);
    assert_eq!(empty["miss"]["reason"], "no_scoped_material");
    assert_eq!(db.stats().unwrap()["sessions"], 0);
    confirmed(
        &db,
        &mut p,
        json!({"project":"other","artifact_type":"avatar","aspect":"subject","rule":"PRIVATE","reason":"test"}),
    );
    action(
        &mut p,
        "taste_learn",
        json!({"project":"studio","artifact_type":"avatar","aspect":"color","rule":"PRIVATE","reason":"test"}),
    );
    assert_eq!(get(&mut p, &q), empty);
    confirmed(
        &db,
        &mut p,
        json!({"project":"studio","artifact_type":"poster","aspect":"layout","rule":"PRIVATE","reason":"test"}),
    );
    q["if_unchanged"] = empty["etag"].clone();
    let other = get(&mut p, &q);
    assert_eq!(other["miss"]["reason"], "other_types");
    q["if_unchanged"] = other["etag"].clone();
    assert_eq!(get(&mut p, &q)["unchanged"], true);
    confirmed(
        &db,
        &mut p,
        json!({"project":"studio","artifact_type":"avatar","channel":"print","aspect":"tone","rule":"PRIVATE","reason":"test"}),
    );
    assert_eq!(get(&mut p, &q)["miss"]["reason"], "scope_or_overrides");
    action(
        &mut p,
        "reference_manage",
        json!({"action":"add","project":"studio","title":"harbor","artifact_type":"avatar","artifact":{"text":"harbor"}}),
    );
    assert_eq!(get(&mut p, &q)["miss"]["reason"], "reference_terms");
    q["task"] = json!("harbor");
    let hit = get(&mut p, &q);
    assert_eq!(hit["references"].as_array().unwrap().len(), 1);
    assert!(hit.get("miss").is_none());
    assert_eq!(hit["preferences"], json!([]));
}

#[test]
fn compact_list_distinguishes_scopes_without_broadening_recall() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    for (project, audience, channel, rule) in [
        ("studio", "销售负责人", "企业微信", "使用问句"),
        ("studio", "订阅读者", "邮件", "使用陈述句"),
        ("", "", "", "通用签名"),
        ("elsewhere", "", "", "其他项目"),
    ] {
        confirmed(
            &db,
            &mut p,
            json!({"project":project,"artifact_type":"poster","aspect":"签名","rule":rule,"reason":"按受众区分","audience":audience,"channel":channel}),
        );
    }
    let pending = action(
        &mut p,
        "taste_learn",
        json!({"project":"studio","artifact_type":"poster","aspect":"签名","rule":"不使用签名","reason":"尚未确认"}),
    );
    let list = action(
        &mut p,
        "taste_list",
        json!({"project":"studio","state":"confirmed"}),
    );
    let entries = list["items"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for row in entries {
        let full = open(&mut p, &row["preference_id"], "detail");
        for key in ["project", "artifact_type", "audience", "channel", "status"] {
            assert_eq!(row[key], full[key], "{row}");
        }
        assert_ne!(row["preference_id"], pending["preference_id"]);
    }
    let personal = action(
        &mut p,
        "taste_list",
        json!({"project":"","state":"confirmed"}),
    );
    assert_eq!(personal["items"].as_array().unwrap().len(), 1);
    assert_eq!(personal["items"][0]["project"], "");
    for (audience, channel, expected) in [
        ("销售负责人", "企业微信", "使用问句"),
        ("订阅读者", "邮件", "使用陈述句"),
        ("销售负责人", "邮件", "通用签名"),
        ("某销售负责人", "企业微信", "通用签名"),
        ("", "企业微信", "通用签名"),
        ("销售负责人", "", "通用签名"),
        ("", "", "通用签名"),
    ] {
        let page = payload(&request(
            &mut p,
            "taste_recall",
            json!({"project":"studio","artifact_type":"poster","audience":audience,"channel":channel}),
        ));
        let rows = page["preferences"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["rule"], expected);
        assert!(rows[0].get("check_overlap").is_none());
        assert!(rows[0].get("has_exceptions").is_none());
    }
    let miss = payload(&request(
        &mut p,
        "taste_recall",
        json!({"project":"studio","artifact_type":"海报","audience":"销售负责人","channel":"企业微信"}),
    ));
    assert_eq!(miss["preferences"], json!([]));
}

fn action_error(p: &mut Protocol, op: &str, args: Value, code: &str) -> String {
    let response = request(p, "taste_action", json!({"op":op,"args":args}));
    assert_eq!(response["result"]["isError"], true, "{response}");
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.len() <= compact::MAX);
    let body: Value = serde_json::from_str(text).unwrap();
    assert_eq!(body["error"]["code"], code);
    body["error"]["message"].as_str().unwrap().to_owned()
}

#[test]
fn argument_errors_point_to_the_operation_field_and_type_before_writing() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let before = db.stats().unwrap();
    for (op, args, field, kind) in [
        (
            "session_manage",
            json!({"action":"create","project":"p","artifact_type":"email","title":"x","goal":"send","constraints":["short"]}),
            "constraints",
            "string",
        ),
        (
            "taste_learn",
            json!({"project":"p","artifact_type":"email","aspect":"title","rule":"Short","reason":"scan","exceptions":["quotes"]}),
            "exceptions",
            "string",
        ),
        (
            "candidate_submit",
            json!({"session_id":"unknown","title":"a","artifact":{"text":"a"}}),
            "round",
            "integer",
        ),
        (
            "review_request",
            json!({"session_id":"unknown","round":0}),
            "round",
            "integer",
        ),
        (
            "candidate_submit",
            json!({"session_id":"unknown","round":"1","title":"b","artifact":{"text":"b"}}),
            "round",
            "integer",
        ),
        (
            "review_request",
            json!({"session_id":"unknown"}),
            "round",
            "integer",
        ),
    ] {
        let message = action_error(&mut p, op, args.clone(), "invalid_input");
        let direct = db.call(op, args, &Access::default()).unwrap_err();
        assert_eq!(direct.code(), "invalid_input");
        assert_eq!(message, direct.to_string());
        let usage = compact::help(op)["args"].as_str().unwrap().to_owned();
        assert!(
            message.contains(op) && message.contains(field) && message.contains(kind),
            "{message}"
        );
        assert!(usage.contains(field) && usage.contains(kind), "{usage}");
    }
    assert_eq!(db.stats().unwrap(), before);
}

#[test]
fn submission_reports_the_transaction_revision_and_keeps_the_freeze_guard() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut a = client(&db);
    let mut b = client(&db);
    let s = action(
        &mut a,
        "session_manage",
        json!({"action":"create","project":"studio","artifact_type":"poster","title":"test","goal":"choose","constraints":"one line"}),
    );
    let id = &s["session_id"];
    let submit =
        |text: &str| json!({"session_id":id,"round":1,"title":text,"artifact":{"text":text}});
    let first = action(&mut a, "candidate_submit", submit("one"));
    assert_eq!(first["revision"], 2);
    assert_eq!(first, action(&mut b, "candidate_submit", submit("one")));
    let second = action(&mut b, "candidate_submit", submit("two"));
    assert_eq!(second["revision"], 3);
    let latest = open(&mut a, id, "summary");
    assert_eq!(second["revision"], latest["revision"]);
    assert_eq!(latest["candidates"].as_array().unwrap().len(), 2);
    let freeze = |revision: &Value| json!({"session_id":id,"round":1,"revision":revision});
    for prior in [&s["revision"], &first["revision"]] {
        action_error(&mut a, "review_request", freeze(prior), "conflict");
    }
    assert_eq!(db.stats().unwrap()["pending"], 0);
    let review = action(&mut b, "review_request", freeze(&second["revision"]));
    assert_eq!(review["status"], "pending");
    assert_eq!(
        review,
        action(&mut a, "review_request", freeze(&second["revision"]))
    );
    action_error(&mut a, "candidate_submit", submit("late"), "conflict");
    assert_eq!(open(&mut a, id, "summary")["revision"], 4);
}

#[test]
fn reading_annotations_never_requires_a_write() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let r = action(
        &mut p,
        "reference_manage",
        json!({"action":"add","project":"studio","artifact_type":"poster","title":"sample","artifact":{"text":"original"}}),
    );
    let id = &r["reference_id"];
    action(
        &mut p,
        "reference_manage",
        json!({"action":"annotate","reference_id":id,"mark":{"aspect":"layout","note":"private note"}}),
    );
    let get = json!({"action":"get","reference_id":id});
    let head = action(&mut p, "reference_manage", get.clone());
    assert_eq!(head["annotation_count"], 1);
    assert!(!head.to_string().contains("private note"));
    for hint in ["taste_open", "annotations", "preview"] {
        assert!(head.to_string().contains(hint), "{head}");
        assert!(compact::help("reference_manage").to_string().contains(hint));
    }
    for (action, hint) in [
        ("list", "search"),
        ("annotate", "annotations"),
        ("preview", "preview"),
    ] {
        let msg = action_error(
            &mut p,
            "reference_manage",
            json!({"action":action,"reference_id":id}),
            "invalid_input",
        );
        assert!(msg.contains(hint), "{msg}");
        if action == "annotate" {
            assert!(msg.contains("mark") && msg.contains("taste_open"));
        }
    }
    action_error(
        &mut p,
        "reference_manage",
        json!({"action":"get","reference_id":id,"mark":{}}),
        "invalid_input",
    );
    let notes = open(&mut p, id, "annotations");
    assert_eq!(notes["value"][0]["mark"]["note"], "private note");
    assert_eq!(open(&mut p, id, "preview")["value"], "original");
    assert_eq!(head, action(&mut p, "reference_manage", get.clone()));
    let full = db
        .call("reference_manage", get, &Access::default())
        .unwrap();
    assert_eq!(full["annotations"], notes["value"]);
}

#[test]
fn filter_changes_can_clear_an_overlap_for_the_same_pointer() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let mut audience_only = Value::Null;
    for (audience, channel) in [("readers", ""), ("", "mail")] {
        let record = confirmed(
            &db,
            &mut p,
            json!({"project":"p","artifact_type":"email",
            "audience":audience,"channel":channel,"aspect":"tone","polarity":"avoid",
            "rule":"\u{0001}".repeat(120),"reason":"sample"}),
        );
        if channel.is_empty() {
            audience_only = record["preference_id"].clone();
        }
    }
    let mut query = json!({"project":"p","artifact_type":"email","audience":"readers","channel":"mail","limit":1,"byte_budget":512});
    let both = payload(&request(&mut p, "taste_recall", query.clone()));
    let item = &both["preferences"][0];
    assert_eq!(item["check_overlap"], true);
    assert_eq!(item["polarity"], "avoid");
    assert!(item.get("has_exceptions").is_none());
    // Whichever rule ranked first, change only the other rule's matching condition.
    let key = if item["preference_id"] == audience_only {
        "channel"
    } else {
        "audience"
    };
    query[key] = json!("other");
    query["if_unchanged"] = both["etag"].clone();
    let one = payload(&request(&mut p, "taste_recall", query));
    assert_eq!(
        one["preferences"][0]["preference_id"],
        item["preference_id"]
    );
    assert_eq!(one["preferences"][0]["partial"], true);
    assert!(one["preferences"][0].get("check_overlap").is_none());
    assert_ne!(one["etag"], both["etag"]);
}

#[test]
fn shortened_scope_keys_are_marked_and_lists_always_advance() {
    let d = tempdir().unwrap();
    let db = Store::open(d.path()).unwrap();
    let mut p = client(&db);
    let key = "🧭".repeat(96);
    let mut ids = std::collections::HashSet::new();
    for i in 0..6 {
        let pref = confirmed(
            &db,
            &mut p,
            json!({"project":key,"artifact_type":key,"aspect":key,
            "audience":format!("{}{i}","🔎".repeat(95)),"channel":key,"rule":"\u{0001}".repeat(96),
            "reason":"test","exceptions":"when quoted"}),
        );
        ids.insert(pref["preference_id"].clone());
    }
    let mut offset = 0;
    loop {
        let page = action(
            &mut p,
            "taste_list",
            json!({"project":key,"state":"confirmed","limit":6,"offset":offset}),
        );
        let rows = page["items"].as_array().unwrap();
        assert!(!rows.is_empty());
        for item in rows {
            let id = &item["preference_id"];
            assert!(ids.remove(id));
            assert_eq!(item["partial"], true);
            assert_eq!(item["scope_partial"], true);
            assert_eq!(open(&mut p, id, "channel")["value"], key);
            assert_eq!(
                open(&mut p, id, "audience")["value"]
                    .as_str()
                    .unwrap()
                    .chars()
                    .count(),
                96
            );
        }
        let Some(next) = page["next_offset"].as_u64() else {
            break;
        };
        assert_eq!(next, offset + rows.len() as u64);
        offset = next;
    }
    assert!(ids.is_empty());
}
