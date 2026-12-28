//! Progressive disclosure for model-facing tools. Never truncate serialized JSON.
//! Summary fields can be shortened; full text and exact JSON are paged by character.
use crate::{assets, check, invalid, knowledge as k, sessions as s, Access, Result, Store};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const MAX: usize = 2048;
const ETAG_LENGTH: usize = 16;
const OPS: &[&str] = &[
    "capture",
    "observe",
    "revise",
    "observations",
    "distill",
    "remove_observation",
    "collect",
    "session_manage",
    "candidate_submit",
    "review_request",
    "review_record",
    "reference_manage",
    "taste_learn",
    "taste_list",
    "taste_confirm",
    "taste_forget",
];
pub fn catalog() -> Value {
    let mut recall = crate::tools::schema::<k::Recall>();
    recall["properties"]["byte_budget"] = json!({"type":"integer","minimum":512,"maximum":MAX,"description":"UTF-8 bytes of result JSON. Default 1536."});
    recall["properties"]["limit"] = json!({"type":"integer","minimum":1,"maximum":12,"default":4});
    recall["properties"]["if_unchanged"] = json!({"type":"string"});
    json!({"tools":[
        {"name":"taste_recall","description":"Read confirmed rules and references for the exact project, type, audience and channel. Skip overridden aspects. Check partial rules, overlaps and exceptions before use. On miss use the brief, never infer saved taste. Reuse etag as if_unchanged.",
            "inputSchema":recall,"annotations":{"readOnlyHint":true,"openWorldHint":false}},
        {"name":"taste_open","description":"Open one ID. Default summary. part: detail, a field (e.g. reason, annotations, result), text, or preview (explicit media). Pass next as offset.",
            "inputSchema":{"type":"object","required":["id"],"additionalProperties":false,
            "properties":{"id":{"type":"string"},"part":{"type":"string"},"offset":{"type":"integer","minimum":0},"if_unchanged":{"type":"string"}}},
            "annotations":{"readOnlyHint":true,"openWorldHint":false}},
        {"name":"taste_action","description":"Omit args for help. Supply args to execute. Filter lists by project. Record real edits only when capture permits. Start reviews only on request. Wait for the user's reply before review_record. Lasting rules need human confirmation.",
            "inputSchema":{"type":"object","additionalProperties":false,"required":["op"],
            "properties":{"op":{"type":"string","enum":OPS},"args":{"type":"object","additionalProperties":true}}},
            "annotations":{"readOnlyHint":false,"destructiveHint":true,"openWorldHint":false}}
    ]})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub op: String,
    pub args: Option<Value>,
}
impl Action {
    pub fn parse(v: Value) -> Result<Self> {
        let a: Self = serde_json::from_value(v)?;
        check(OPS.contains(&a.op.as_str()), "Unknown operation")?;
        check(
            a.args.as_ref().is_none_or(Value::is_object),
            "args must be an object",
        )?;
        Ok(a)
    }
}
pub fn help(name: &str) -> Value {
    let usage = match name {
        "capture"=>"project, mode? (off | feedback | artifacts). Omit mode to read. A change requires human approval. Only request on explicit instruction.",
        "observe"=>"Only if capture is enabled. project, artifact_type, aspect, user_reply (verbatim). Optional audience, channel, hypothesis (guess only), stable event_id, parent_id (revised observation), artifact (artifacts mode only). Never infer approval.",
        "revise"=>"observation_id, change (what actually changed), artifact? (artifacts mode only). One immutable revision. Use its observation_id as parent_id for further feedback.",
        "observations"=>"project, artifact_type?, aspect?, limit?, offset?. Unconfirmed history. Read exact user_reply and change via taste_open(id=observation_id,part=detail).",
        "distill"=>"project, artifact_type, audience?, channel?, aspect?, limit?, offset?. Group recurring aspects across separate drafts. Open observation_ids to inspect quotes and disagreements. Use taste_learn only on request.",
        "remove_observation"=>"observation_id. Explicit deletion access required. Linked evidence and parent revisions are protected.",
        "collect"=>"Save a requested reference: project, artifact_type, title, artifact ({text}, {path}, {asset_id} or {base64}), source?, notes?, tags?, mark?:{aspect,note,region? or lines? or time_ms?}, embedding?:{model,values}. An empty project shares across projects.",
        "session_manage" => concat!(
            "action=info returns executable/home/import_root. ",
            "list(project, state?, limit?, offset?) for this exact project. ",
            "create(project, artifact_type, title, goal, audience?, channel?, constraints?: string) ",
            "only for requested comparisons. get(session_id, round?). ",
            "Use taste_open(id=session_id) to refresh."
        ),
        "candidate_submit" => concat!(
            "session_id, round (required positive integer), title, artifact ",
            "(one of {text}, {path} relative to import_root, {asset_id}, {base64}). ",
            "Optional design_intent, parents (earlier candidate IDs), references (ref IDs), ",
            "applied_preferences (confirmed IDs). Returns the current session revision. ",
            "Refresh and verify the candidate set on retries or concurrent edits."
        ),
        "review_request" => concat!(
            "session_id, round (required positive integer). Optional revision ",
            "(latest session revision after submissions), blind (default true), question. ",
            "On conflict refresh and verify the candidates. Freezes the round. ",
            "Use taste_open(id=review_id,part=preview). Show the work in frozen order and wait."
        ),
        "review_record" => concat!(
            "review_id, user_reply (actual wording), decision (select | revise | reject_all), ",
            "base_candidate (letter or ID), feedback?, aspect?, ",
            "preserve?: [{candidate_id: letter or ID,mark:{aspect,note?,region?:[x,y,w,h]}}]. ",
            "Select requires a final base. Mixing means revise. ",
            "Reject all takes no base or picks. This never creates rules."
        ),
        "reference_manage" => concat!(
            "Read with action=search(project, artifact_type?, query?, limit?, offset?) ",
            "or similar(project,artifact_type,reference_id OR embedding:{model,values},limit?,offset?) or get(reference_id). Use taste_open(id=reference_id,part=annotations) ",
            "for notes or part=preview for media. ",
            "Write via add(project, artifact_type, title, artifact, source?, notes?, tags?) ",
            "with {text}, {path} under import_root or {asset_id}. Empty project means personal. ",
            "annotate(reference_id, mark:{aspect,note,region? or lines? or time_ms?}) adds a note. ",
            "remove(reference_id) requires delete capability."
        ),
        "taste_learn" => concat!(
            "Only on request. project (explicit empty string for personal), ",
            "artifact_type (* for all), aspect, rule, reason, exceptions?: string, ",
            "channel?, audience?, review_id?, polarity? (prefer | avoid). ",
            "Optional observation_ids (2..8 independent same-scope sources), valid_until (YYYY-MM-DD), supersedes (same scope ID). Creates a proposal pending human confirmation."
        ),
        "taste_list" => concat!(
            "Locate by exact project (empty for personal). Optional state (confirmed | proposed | retired | expired), ",
            "limit, offset. Omit project only for an explicit library-wide request. ",
            "Read partial scopes with taste_open(id=preference_id,part=detail). ",
            "Apply only matches from taste_recall with the original scope."
        ),
        "taste_confirm" => concat!(
            "preference_id. Show the exact rule and scope first. ",
            "Requires native approval. Never approve for the user."
        ),
        "taste_forget" => "preference_id. Remove just that rule after explicit authorization. Review evidence stays.",
        _ => "Unknown operation",
    };
    json!({"op":name,"args":usage})
}
fn short(v: &Value, limit: usize) -> Value {
    let Some(s) = v.as_str() else {
        return v.clone();
    };
    let mut iter = s.chars();
    let mut head: String = iter.by_ref().take(limit).collect();
    if iter.next().is_some() {
        head.push('…')
    }
    json!(head)
}
fn fields(v: &Value, keys: &[&str]) -> Value {
    let mut out = json!({});
    for k in keys {
        if !v[*k].is_null() {
            out[*k] = v[*k].clone()
        }
    }
    out
}
fn summary(v: &Value) -> Value {
    let mut out = fields(
        v,
        &[
            "capture",
            "observation_id",
            "parent_id",
            "observation_ids",
            "score",
            "valid_until",
            "supersedes",
            "retired_by",
            "session_id",
            "round",
            "revision",
            "status",
            "review_id",
            "previous_review_id",
            "preference_id",
            "candidate_id",
            "reference_id",
            "check_overlap",
            "polarity",
            "mime",
            "annotation_count",
            "count",
            "winner",
            "view_round",
        ],
    );
    for k in [
        "user_reply",
        "title",
        "project",
        "artifact_type",
        "audience",
        "channel",
        "aspect",
        "rule",
    ] {
        if !v[k].is_null() {
            let part = short(&v[k], if k == "rule" { 96 } else { 48 });
            if part != v[k] {
                out["partial"] = json!(true);
                if v.get("preference_id").is_some()
                    && matches!(k, "project" | "artifact_type" | "audience" | "channel")
                {
                    out["scope_partial"] = json!(true);
                }
            }
            out[k] = part;
        }
    }
    if v["change"].is_string() {
        out["revised"] = json!(true);
    }
    if v["exceptions"].as_str().is_some_and(|s| !s.is_empty()) {
        out["has_exceptions"] = json!(true)
    }
    if v["result"].is_object() {
        out["decision"] = v["result"]["decision"].clone();
        out["base_candidate"] = v["result"]["base_candidate"].clone();
        out["preserved"] = json!(v["result"]["preserve"].as_array().map_or(0, Vec::len));
    }
    if v["previous_result"].is_object() {
        out["previous_review_id"] = v["previous_result"]["review_id"].clone()
    }
    if v["review"].is_object() {
        out["review_id"] = v["review"]["review_id"].clone()
    }
    if let Some(xs) = v["candidates"].as_array() {
        out["candidates"] = Value::Array(
            xs.iter()
                .map(|x| x.get("candidate_id").unwrap_or(x).clone())
                .collect(),
        );
    }
    out
}
fn etag(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string()))[..ETAG_LENGTH].to_owned()
}
fn stamp(mut out: Value, prior: Option<&str>) -> Value {
    let hash = etag(&out);
    if prior == Some(hash.as_str()) {
        return json!({"unchanged":true,"etag":hash});
    }
    out["etag"] = json!(hash);
    out
}
fn size(v: &Value) -> usize {
    v.to_string().len()
}
fn page_value(v: Value, offset: usize, prior: Option<&str>) -> Result<Value> {
    if offset == 0 && size(&v) + 64 <= MAX {
        return Ok(stamp(
            if v.is_object() { v } else { json!({"value":v}) },
            prior,
        ));
    }
    let (source, encoding) = match v {
        Value::String(s) => (s, "text"),
        _ => (v.to_string(), "json"),
    };
    let mut chars = source.chars().skip(offset).peekable();
    check(chars.peek().is_some(), "Offset outside the requested part")?;
    // Charge exact JSON escaping cost, not character count or an assumed tokenizer.
    let mut bytes = 0;
    let mut page = String::new();
    let mut next = offset;
    while let Some(&ch) = chars.peek() {
        let cost = match ch {
            '"' | '\\' | '\n' | '\t' | '\r' => 2,
            c if c.is_control() => 6,
            c => c.len_utf8(),
        };
        if bytes + cost > MAX - 128 {
            break;
        }
        bytes += cost;
        page.push(ch);
        next += 1;
        chars.next();
    }
    let mut out = json!({"chunk":page,"encoding":encoding,"offset":offset});
    if chars.peek().is_some() {
        out["next"] = json!(next)
    }
    Ok(stamp(out, prior))
}

// Charge serialized UTF-8 (including escapes) and the comma between items.
fn append_if_fits(items: &mut Vec<Value>, item: Value, remaining: &mut usize) -> Option<Value> {
    let cost = size(&item) + usize::from(!items.is_empty());
    if cost > *remaining {
        return Some(item);
    }
    *remaining -= cost;
    items.push(item);
    None
}

fn recall(c: &Connection, mut args: Value) -> Result<Value> {
    let prev = args.as_object_mut().and_then(|o| o.remove("if_unchanged"));
    check(
        prev.as_ref().is_none_or(Value::is_string),
        "if_unchanged must be a string",
    )?;
    let a: k::Recall = serde_json::from_value(args)?;
    let budget = a.byte_budget.unwrap_or(1536) as usize;
    let limit = a.limit.unwrap_or(4) as usize;
    check(
        (512..=MAX).contains(&budget) && (1..=12).contains(&limit),
        "Invalid budget or limit",
    )?;
    let page = k::matches(c, &a, limit)?;
    let mut out = k::recall_result(c, &a, &page)?;
    // Reserve the exact stamp overhead. Switching false to true only saves space.
    let stamp_bytes = r#","etag":"""#.len() + ETAG_LENGTH;
    let mut remaining = budget - size(&out) - stamp_bytes;
    for (key, record) in page.items {
        let mut item = summary(&record);
        if key != "observations" {
            item.as_object_mut().unwrap().remove("status");
        }
        let items = out[key].as_array_mut().unwrap();
        let Some(item) = append_if_fits(items, item, &mut remaining) else {
            continue;
        };
        // An overlap belongs to this query. Opening the stored rule cannot recover
        // it. Keep decision flags from the summary even when the label won't fit.
        let mut pointer = fields(
            &item,
            &[
                "observation_id",
                "status",
                "preference_id",
                "reference_id",
                "polarity",
                "check_overlap",
                "has_exceptions",
            ],
        );
        pointer["partial"] = json!(true);
        let label = if key != "references" {
            "aspect"
        } else {
            "title"
        };
        pointer[label] = short(&item[label], 18);
        if let Some(mut bare) = append_if_fits(items, pointer, &mut remaining) {
            bare.as_object_mut().unwrap().remove(label);
            append_if_fits(items, bare, &mut remaining);
        }
        out["truncated"] = json!(true);
    }
    Ok(stamp(out, prev.as_ref().and_then(Value::as_str)))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    id: String,
    part: Option<String>,
    #[serde(default)]
    offset: usize,
    if_unchanged: Option<String>,
}
fn open(c: &mut Connection, req: Open, access: &Access) -> Result<Value> {
    let id = &req.id;
    let part = req.part.as_deref().unwrap_or("summary");
    crate::key(id, "id", true)?;
    let prior = req.if_unchanged.as_deref();
    let tx = c.transaction()?;
    let preview = part == "preview";
    if preview && prior.is_some() && id.starts_with("rev_") {
        let metadata = fields(
            &s::get(&tx, id)?,
            &["review_id", "status", "labels", "round"],
        );
        if prior == Some(&etag(&metadata)) {
            return Ok(json!({"unchanged":true,"etag":prior}));
        }
    }
    let mut v = match id.split('_').next().unwrap_or("") {
        "obs" => crate::feedback::get(&tx,id)?,
        "pref" => k::rule(&tx, id)?,
        "ref" if matches!(part, "annotations" | "detail") => k::get_ref(&tx, id)?,
        "ref" => k::ref_header(&tx, id)?,
        "can" => s::candidate(&tx, id)?,
        "rev" if !preview && !matches!(part,"detail"|"cards"|"session")=>s::get(&tx,id)?,
        "rev" => s::board(&tx, id, preview)?,
        "ses" if part == "summary" => s::overview(&tx, id)?,
        "ses" if !matches!(part, "detail" | "previous_result" | "candidates" | "review") => s::session(&tx, id)?,
        "ses" => s::sessions(
            &tx,
            s::Sessions::Get {
                session_id: id.clone(),
                round: None,
            },
            access,
        )?,
        "sha256"=>crate::one(&tx,"SELECT json_object('asset_id',id,'mime',mime,'bytes',bytes,'width',width,'height',height) FROM assets WHERE id=?",[id],"asset")?,
        _ => return Err(invalid("Expected a stored resource ID")),
    };
    if preview && id.starts_with("rev_") {
        let mut out = fields(&v, &["review_id", "status", "labels", "round"]);
        if let Some(image) = v.as_object_mut().unwrap().remove("image") {
            let mut result = stamp(out, prior);
            if result["unchanged"] != true {
                result["image"] = image
            }
            return Ok(result);
        }
        let mut snippets = json!({});
        for card in v["cards"].as_array().unwrap() {
            snippets[card["label"].as_str().unwrap()] = if let Some(t) = card.get("excerpt") {
                short(
                    t,
                    ((MAX - 820) / v["cards"].as_array().unwrap().len() / 4).min(200),
                )
            } else {
                card["mime"].clone()
            };
        }
        out["samples"] = snippets;
        return page_value(out, req.offset, prior);
    }
    if preview || part == "text" {
        let aid = v["asset_id"]
            .as_str()
            .ok_or_else(|| invalid("Choose an image, reference, text or candidate ID"))?;
        if preview && prior == Some(&etag(&json!(aid))) {
            return Ok(json!({"unchanged":true,"etag":prior}));
        }
        let mut data = assets::preview(&tx, aid)?;
        if let Some(text) = data.as_object_mut().unwrap().remove("text") {
            return page_value(text, req.offset, prior);
        }
        check(preview, "This asset is not text")?;
        data["etag"] = json!(etag(&json!(aid)));
        return Ok(data);
    }
    let val = match part {
        "summary" => {
            let mut out = summary(&v);
            if v.get("asset_id").is_some() {
                out["asset_id"] = v["asset_id"].clone()
            }
            out
        }
        "detail" => v,
        "image" => return Err(invalid("Use part=preview for media")),
        field => v
            .get_mut(field)
            .ok_or_else(|| invalid("Unknown part. Request detail to inspect fields."))?
            .take(),
    };
    page_value(val, req.offset, prior)
}
impl Store {
    /// CLI counterpart of the default model-facing catalog. Never print base64
    /// to a terminal in this mode. Use export for images.
    pub fn call_compact(&self, name: &str, args: Value, access: &Access) -> Result<Value> {
        let op;
        let (name, args) = match name {
            "taste_action" => {
                let action = Action::parse(args)?;
                let Some(args) = action.args else {
                    return Ok(help(&action.op));
                };
                op = action.op;
                (op.as_str(), args)
            }
            "taste_open" | "taste_recall" => (name, args),
            _ => return Err(invalid("Use taste_recall, taste_open or taste_action")),
        };
        let mut out = execute(&mut self.connection()?, name, args, access)?;
        if out
            .as_object_mut()
            .and_then(|o| o.remove("image"))
            .is_some()
        {
            out["preview_available"] = json!(true);
        }
        Ok(out)
    }
}

pub(crate) fn execute(
    c: &mut Connection,
    name: &str,
    mut args: Value,
    access: &Access,
) -> Result<Value> {
    if name == "taste_recall" {
        let snapshot = c.transaction()?;
        return recall(&snapshot, args);
    }
    if name == "taste_open" {
        return open(c, serde_json::from_value(args)?, access);
    }
    // Compact convenience verbs never accept a nested action override.
    let name = match name {
        "observe" | "revise" | "observations" | "distill" | "remove_observation" | "collect" => {
            check(
                args.get("action").is_none(),
                "Omit action for compact verbs",
            )?;
            args["action"] = json!(match name {
                "observations" => "list",
                "remove_observation" => "remove",
                "collect" => "add",
                _ => name,
            });
            if name == "collect" {
                "reference_manage"
            } else {
                "feedback_manage"
            }
        }
        _ => name,
    };
    if name == "reference_manage" {
        match args["action"].as_str() {
            Some("get") => {
                // Validate the whole action, but read only the header and count.
                let k::Reference::Get { reference_id } = serde_json::from_value(args)? else {
                    return Err(invalid("Expected reference_manage.get"));
                };
                let mut head = summary(&k::ref_header(c, &reference_id)?);
                head["read"] = json!("taste_open(id=reference_id,part=annotations) for notes or part=preview for media.");
                return page_value(head, 0, None);
            }
            Some("list") => {
                return Err(invalid(
                    "Use reference_manage with action=search and the project.",
                ))
            }
            Some("preview") => {
                return Err(invalid(
                    "Use taste_open(id=reference_id,part=preview) for media.",
                ))
            }
            Some("annotate")
                if !args["mark"]["aspect"].is_string() || !args["mark"]["note"].is_string() =>
            {
                return Err(invalid("reference_manage.annotate writes a note and requires mark with string fields aspect and note. To read, use taste_open(id=reference_id,part=annotations)."));
            }
            _ => {}
        }
    }
    let offset = args["offset"].as_u64().unwrap_or(0);
    if matches!(name, "taste_list")
        || matches!(
            args["action"].as_str(),
            Some("list" | "search" | "similar" | "distill")
        )
    {
        let limit = if args["limit"].is_null() {
            5
        } else {
            args["limit"]
                .as_u64()
                .ok_or_else(|| invalid("Invalid limit"))?
                .min(8)
        };
        args["limit"] = json!(limit);
    }
    let v = Store::dispatch(c, name, args, access)?;
    if let Some(items) = v["items"].as_array() {
        let mut out = json!({"items":[]});
        if v["truncated"] == true {
            out["truncated"] = json!(true);
        }
        if name == "feedback_manage" {
            out["usage"] = json!("Unconfirmed evidence. Inspect quotes before proposing a rule.");
        }
        if name == "taste_list" {
            out["usage"] =
                json!("Locate only. Apply rules via taste_recall with the original scope.");
        }
        // Leave room for next_offset. Count only the records that were emitted.
        let mut remaining = MAX - size(&out) - 64;
        let rows = out["items"].as_array_mut().unwrap();
        for item in items {
            if append_if_fits(rows, summary(item), &mut remaining).is_some() {
                if rows.is_empty() {
                    // Never issue a cursor that points back to the same oversized row.
                    let mut pointer = fields(
                        item,
                        &[
                            "session_id",
                            "preference_id",
                            "reference_id",
                            "observation_id",
                            "status",
                        ],
                    );
                    pointer["partial"] = json!(true);
                    if name == "taste_list" {
                        pointer["scope_partial"] = json!(true);
                    }
                    check(
                        append_if_fits(rows, pointer, &mut remaining).is_none(),
                        "Record identifier exceeds the list budget",
                    )?;
                }
                break;
            }
        }
        let n = out["items"].as_array().unwrap().len();
        if n < items.len() || v["more"] == true {
            out["next_offset"] = json!(offset + n as u64)
        }
        return Ok(out);
    }
    if v.get("executable").is_some() || v.get("forgotten").is_some() || v.get("removed").is_some() {
        return page_value(v, 0, None);
    }
    page_value(summary(&v), 0, None)
}
