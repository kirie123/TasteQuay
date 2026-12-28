//! The review is a frozen presentation order, not a live view over future submissions.
use crate::{
    assets::Artifact, check, conflict, field, id, key, many, now, one, page, Access, Error, Result,
};
use rand::seq::SliceRandom;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Sessions {
    /// Show the local executable, import root, limits and data home.
    Info,
    Create {
        title: String,
        project: String,
        artifact_type: String,
        goal: String,
        #[serde(default)]
        audience: String,
        #[serde(default)]
        channel: String,
        /// Plain-language constraints, including things that must not change.
        #[serde(default)]
        constraints: String,
    },
    Get {
        session_id: String,
        round: Option<u32>,
    },
    List {
        project: Option<String>,
        state: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    },
}
const HEADER: &str =
    "json_object('session_id',id,'project',project,'title',title,'artifact_type',kind,
        'goal',goal,'brief',json(brief),'status',state,'round',round,'winner',winner,
        'created',created,'updated',updated,'revision',revision)";
pub(crate) fn session(c: &Connection, sid: &str) -> Result<Value> {
    one(
        c,
        &format!("SELECT {HEADER} FROM sessions WHERE id=?"),
        [sid],
        "session",
    )
}
/// Resume without reading prior feedback, lineage or design notes.
pub(crate) fn overview(c: &Connection, sid: &str) -> Result<Value> {
    one(
        c,
        "SELECT json_object('session_id',s.id,'title',title,'project',project,
        'artifact_type',kind,'status',state,'round',round,'revision',revision,'winner',winner,
        'review_id',(SELECT id FROM reviews WHERE session_id=s.id AND round=s.round),
        'previous_review_id',(SELECT id FROM reviews WHERE session_id=s.id AND round=s.round-1),
        'candidates',json((SELECT json_group_array(id ORDER BY rowid) FROM candidates
            WHERE session_id=s.id AND round=s.round))) FROM sessions s WHERE s.id=?",
        [sid],
        "session",
    )
}
const CANDIDATE: &str =
    "SELECT json_object('candidate_id',k.id,'session_id',session_id,'round',round,
    'asset_id',asset_id,'mime',a.mime,'bytes',a.bytes,'width',a.width,'height',a.height,
    'title',title,'design_intent',intent,'lineage',json(lineage),'created',k.created)
    FROM candidates k JOIN assets a ON k.asset_id=a.id";
pub fn sessions(c: &Connection, cmd: Sessions, access: &Access) -> Result<Value> {
    match cmd {
        Sessions::Info => {
            let db: String = c.query_row(
                "SELECT file FROM pragma_database_list WHERE name='main'",
                [],
                |r| r.get(0),
            )?;
            Ok(
                json!({"executable":std::env::current_exe()?, "home":std::path::Path::new(&db).parent(),
               "import_root":access.import_root, "max_file_bytes":crate::assets::MAX_BYTES,"mcp_max_line":crate::mcp::MAX_LINE}),
            )
        }
        Sessions::Create {
            title,
            project,
            artifact_type,
            goal,
            audience,
            channel,
            constraints,
        } => {
            field(&title, "title", 160, true)?;
            key(&project, "project", true)?;
            key(&artifact_type, "artifact_type", true)?;
            field(&goal, "goal", 2048, true)?;
            key(&audience, "audience", false)?;
            key(&channel, "channel", false)?;
            field(&constraints, "constraints", 4096, false)?;
            let sid = id("ses");
            let brief = json!({"audience":audience,"channel":channel,"constraints":constraints});
            c.execute(
                "INSERT INTO sessions(id,project,title,kind,goal,brief,state,round,created,updated)
                VALUES(?1,?2,?3,?4,?5,?6,'drafting',1,?7,?7)",
                params![
                    sid,
                    project,
                    title,
                    artifact_type,
                    goal,
                    brief.to_string(),
                    now()
                ],
            )?;
            session(c, &sid)
        }
        Sessions::Get {
            session_id: sid,
            round,
        } => {
            let mut s = session(c, &sid)?;
            let current = s["round"].as_u64().unwrap() as u32;
            let r = round.unwrap_or(current);
            check(r > 0 && r <= current, "Round not available")?;
            s["view_round"] = json!(r);
            s["candidates"] = json!(many(
                c,
                &format!("{CANDIDATE} WHERE k.session_id=? AND k.round=? ORDER BY k.rowid"),
                params![sid, r]
            )?);
            s["review"] = c
                .query_row(
                    &format!("SELECT {REVIEW} FROM reviews WHERE session_id=? AND round=?"),
                    params![sid, r],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(Value::Null);
            if r > 1 {
                s["previous_result"] = c.query_row(
                    "SELECT result FROM reviews WHERE session_id=? AND round=?",
                    params![sid, r - 1],
                    |r| r.get(0),
                )?;
            }
            Ok(s)
        }
        Sessions::List {
            project,
            state,
            limit,
            offset,
        } => {
            let (n, o) = page(limit, offset)?;
            let mut items=many(c,"SELECT json_object('session_id',s.id,'title',title,'project',project,'artifact_type',kind,
                'status',state,'updated',updated,'round',round,'review_id',(SELECT id FROM reviews WHERE session_id=s.id AND round=s.round),
                'count',(SELECT count(*) FROM candidates WHERE session_id=s.id AND round=s.round))
                FROM sessions s WHERE (?1 IS NULL OR project=?1) AND (?2 IS NULL OR state=?2)
                ORDER BY updated DESC,id DESC LIMIT ?3 OFFSET ?4",params![project,state,n+1,o])?;
            let more = items.len() > n as usize;
            items.truncate(n as usize);
            Ok(json!({"items":items,"more":more}))
        }
    }
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub session_id: String,
    #[schemars(range(min = 1))]
    pub round: u32,
    pub title: String,
    pub artifact: Artifact,
    #[serde(default)]
    pub design_intent: String,
    /// Candidate IDs from earlier rounds of this same session.
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub references: Vec<String>,
    #[serde(default)]
    pub applied_preferences: Vec<String>,
}
fn unique(ids: &[String], max: usize) -> Result<()> {
    check(
        ids.len() <= max
            && ids.iter().collect::<HashSet<_>>().len() == ids.len()
            && ids.iter().all(|v| !v.is_empty() && v.len() <= 96),
        "Invalid, excessive or duplicate IDs",
    )
}
pub(crate) fn candidate(c: &Connection, cid: &str) -> Result<Value> {
    one(c, &format!("{CANDIDATE} WHERE k.id=?"), [cid], "candidate")
}
pub fn submit(c: &mut Connection, access: &Access, a: Candidate) -> Result<Value> {
    field(&a.title, "title", 160, true)?;
    field(&a.design_intent, "design_intent", 1024, false)?;
    unique(&a.parents, 12)?;
    unique(&a.references, 30)?;
    unique(&a.applied_preferences, 30)?;
    // Decode before acquiring the writer lock. Recheck the round inside the transaction.
    let asset = a.artifact.prepare(access)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let s = session(&tx, &a.session_id)?;
    let sid = &a.session_id;
    let lineage = json!({"parents":a.parents,"references":a.references,"applied_preferences":a.applied_preferences});
    let existing: Option<Value> = tx
        .query_row(
            &format!("{CANDIDATE} WHERE session_id=? AND round=? AND asset_id=?"),
            params![sid, a.round, asset.id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(mut old) = existing {
        if old["title"] == a.title
            && old["design_intent"] == a.design_intent
            && old["lineage"] == lineage
        {
            // A retry observes the current session without advancing its version.
            old["revision"] = s["revision"].clone();
            return Ok(old);
        }
        return Err(conflict("This artifact is already in the round"));
    }
    if s["round"] != a.round || s["status"] == "pending" || s["status"] == "finalized" {
        return Err(conflict(
            "Round closed. Refresh the session before submitting.",
        ));
    }
    let count: u32 = tx.query_row(
        "SELECT count(*) FROM candidates WHERE session_id=? AND round=?",
        params![sid, a.round],
        |r| r.get(0),
    )?;
    check(count < 12, "Maximum 12 candidates in a round")?;
    for parent in &a.parents {
        check(
            tx.prepare("SELECT 1 FROM candidates WHERE id=? AND session_id=? AND round<?")?
                .exists(params![parent, sid, a.round])?,
            "Invalid parent",
        )?;
    }
    let project = s["project"].as_str().unwrap();
    for r in &a.references {
        check(
            tx.prepare("SELECT 1 FROM refs WHERE id=? AND project IN ('',?)")?
                .exists(params![r, project])?,
            "Invalid reference for project",
        )?;
    }
    for p in &a.applied_preferences {
        check(
            tx.prepare(
                "SELECT 1 FROM active_rules WHERE id=? AND project IN ('',?)
                 AND kind IN ('*',?,?) AND audience IN ('',?) AND channel IN ('',?)",
            )?
            .exists(params![
                p,
                project,
                s["artifact_type"].as_str(),
                crate::knowledge::family(s["artifact_type"].as_str().unwrap()),
                s["brief"]["audience"].as_str(),
                s["brief"]["channel"].as_str()
            ])?,
            "Invalid preference for project",
        )?;
    }
    let cid = id("can");
    let time = now();
    asset.insert(&tx)?;
    tx.execute("INSERT INTO candidates(id,session_id,round,asset_id,title,intent,lineage,created) VALUES(?,?,?,?,?,?,?,?)",
        params![cid,sid,a.round,asset.id,a.title,a.design_intent,lineage.to_string(),time])?;
    let revision: u64 = tx.query_row(
        "UPDATE sessions SET updated=?,revision=revision+1 WHERE id=? RETURNING revision",
        params![time, sid],
        |row| row.get(0),
    )?;
    let mut result = candidate(&tx, &cid)?;
    result["revision"] = json!(revision);
    tx.commit()?;
    Ok(result)
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub aspect: String,
    #[serde(default)]
    pub note: String,
    /// Normalized top-left x, y, width and height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<[f64; 4]>,
    /// Interval in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_ms: Option<[u32; 2]>,
    /// One-based inclusive range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<[u32; 2]>,
}
impl Mark {
    pub fn validate(&self) -> Result<()> {
        key(&self.aspect, "aspect", true)?;
        field(&self.note, "note", 512, false)?;
        check(
            [
                self.region.is_some(),
                self.time_ms.is_some(),
                self.lines.is_some(),
            ]
            .into_iter()
            .filter(|x| *x)
            .count()
                <= 1,
            "Choose only one location type",
        )?;
        if let Some([x, y, w, h]) = self.region {
            check(
                x >= 0. && y >= 0. && w > 0. && h > 0. && x + w <= 1.000001 && y + h <= 1.000001,
                "Region must be inside the image",
            )?;
        }
        if let Some([s, e]) = self.time_ms {
            check(s < e, "Invalid interval")?
        }
        if let Some([s, e]) = self.lines {
            check(s > 0 && s <= e, "Invalid line range")?
        }
        Ok(())
    }
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub session_id: String,
    #[schemars(range(min = 1))]
    pub round: u32,
    /// Optional compare-and-swap guard against a late submission.
    pub revision: Option<u64>,
    #[serde(default)]
    pub question: String,
    /// Hide titles, intent, lineage and generator metadata from the comparison.
    pub blind: Option<bool>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewId {
    pub review_id: String,
    /// Return a labeled contact sheet for images, or short text samples inline.
    #[serde(default)]
    pub preview: bool,
}

const REVIEW:&str="json_object('review_id',id,'session_id',session_id,'round',round,
    'status',iif(result IS NULL,'pending','decided'),'blind',json(iif(blind,'true','false')),
    'candidates',json(ordered_ids),'question',question,'result',json(result),'created',created,'decided',decided)";
pub fn get(c: &Connection, rid: &str) -> Result<Value> {
    let mut r = one(
        c,
        &format!("SELECT {REVIEW} FROM reviews WHERE id=?"),
        [rid],
        "review",
    )?;
    r["labels"] = Value::Object(
        r["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, k)| (((b'A' + i as u8) as char).to_string(), k.clone()))
            .collect(),
    );
    Ok(r)
}
pub fn request(c: &mut Connection, a: Request) -> Result<Value> {
    field(&a.question, "question", 512, false)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let s = session(&tx, &a.session_id)?;
    if s["round"] != a.round || s["status"] == "finalized" {
        return Err(conflict("Round closed"));
    }
    let blind = a.blind.unwrap_or(true);
    if let Some(existing) = tx
        .query_row(
            "SELECT id FROM reviews WHERE session_id=? AND round=? AND blind=? AND question=?",
            params![a.session_id, a.round, blind, a.question],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
        return get(&tx, &existing);
    }
    if s["status"] == "pending" || a.revision.is_some_and(|v| s["revision"] != v) {
        return Err(conflict("Session changed. Refresh before opening review."));
    }
    let mut order = tx
        .prepare("SELECT id FROM candidates WHERE session_id=? AND round=? ORDER BY rowid")?
        .query_map(params![a.session_id, a.round], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    check(!order.is_empty(), "Submit at least one candidate first")?;
    if blind {
        order.shuffle(&mut rand::thread_rng());
    }
    let rid = id("rev");
    let time = now();
    tx.execute("INSERT INTO reviews(id,session_id,round,blind,ordered_ids,question,created) VALUES(?,?,?,?,?,?,?)",
        params![rid,a.session_id,a.round,blind,json!(order).to_string(),a.question,time])?;
    tx.execute(
        "UPDATE sessions SET updated=?,state='pending',revision=revision+1 WHERE id=?",
        params![time, a.session_id],
    )?;
    let result = get(&tx, &rid)?;
    tx.commit()?;
    Ok(result)
}
/// The blind board deliberately omits author-entered titles, provenance and timestamps per item.
pub fn board(c: &Connection, rid: &str, preview: bool) -> Result<Value> {
    let mut review = get(c, rid)?;
    let s = session(c, review["session_id"].as_str().unwrap())?;
    let mut cards = vec![];
    for k in review["candidates"].as_array().unwrap() {
        let mut card = one(
            c,
            &format!("{CANDIDATE} WHERE k.id=?"),
            [k.as_str().unwrap()],
            "candidate",
        )?;
        if review["blind"] == true {
            card.as_object_mut().unwrap().retain(|k, _| {
                matches!(
                    k.as_str(),
                    "candidate_id" | "asset_id" | "mime" | "width" | "height" | "bytes"
                )
            });
        }
        cards.push(card);
    }
    for (i, card) in cards.iter_mut().enumerate() {
        card["label"] = json!(((b'A' + i as u8) as char).to_string());
        if preview && card["mime"] == "text/plain" {
            let data: Vec<u8> = c.query_row(
                "SELECT substr(body,1,1201) FROM assets WHERE id=?",
                [card["asset_id"].as_str()],
                |row| row.get(0),
            )?;
            let excerpt = &data[..data.len().min(1200)];
            let excerpt = match std::str::from_utf8(excerpt) {
                Ok(s) => s,
                Err(e) => std::str::from_utf8(&excerpt[..e.valid_up_to()]).unwrap_or_default(),
            };
            card["excerpt"] = json!(excerpt);
            card["truncated"] = json!(data.len() > 1200);
        }
    }
    if preview
        && cards
            .iter()
            .all(|v| v["mime"].as_str().is_some_and(|s| s.starts_with("image/")))
    {
        use base64::Engine;
        let bytes = crate::sheet::compose(c, &cards)?;
        review["image"] = json!({"mimeType":"image/jpeg","data":base64::engine::general_purpose::STANDARD.encode(bytes)});
    }
    review["cards"] = json!(cards);
    review["session"] = s;
    Ok(review)
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub candidate_id: String,
    pub mark: Mark,
}
#[derive(Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Select,
    Revise,
    RejectAll,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Quote the actual response. Attributed feedback, not authenticated approval.
    pub user_reply: String,
    /// Optional feedback dimension for a capture-enabled project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect: Option<String>,
    pub review_id: String,
    pub decision: Action,
    pub base_candidate: Option<String>,
    #[serde(default)]
    pub preserve: Vec<Pick>,
    #[serde(default)]
    pub feedback: String,
}
pub fn decide(c: &mut Connection, mut d: Decision) -> Result<Value> {
    field(&d.user_reply, "user_reply", 2048, true)?;
    field(&d.feedback, "feedback", 4096, false)?;
    check(d.preserve.len() <= 48, "Too many marks")?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let r = get(&tx, &d.review_id)?;
    // Resolve human-facing letters only against the immutable review order.
    for cid in d
        .base_candidate
        .iter_mut()
        .chain(d.preserve.iter_mut().map(|p| &mut p.candidate_id))
    {
        if cid.len() == 1 {
            *cid = r["labels"][cid.to_ascii_uppercase()]
                .as_str()
                .ok_or_else(|| crate::invalid("Unknown review label"))?
                .to_owned();
        }
    }
    let result = json!(d);
    if r["status"] == "decided" {
        if r["result"] == result {
            return Ok(r);
        }
        return Err(conflict(
            "Already decided. Reload to see the recorded choice.",
        ));
    }
    let order = r["candidates"].as_array().unwrap();
    if let Some(cid) = &d.base_candidate {
        check(
            order.iter().any(|k| k == cid),
            "Base candidate outside this review",
        )?;
    }
    for p in &d.preserve {
        check(
            order.iter().any(|k| k == &p.candidate_id),
            "Mark outside this review",
        )?;
        p.mark.validate()?;
    }
    match d.decision {
        Action::Select => {
            check(d.base_candidate.is_some(), "Choose a final candidate")?;
            check(
                d.preserve
                    .iter()
                    .all(|p| Some(&p.candidate_id) == d.base_candidate.as_ref()),
                "Mixing candidates requires a revision",
            )?;
        }
        Action::RejectAll => check(
            d.base_candidate.is_none() && d.preserve.is_empty(),
            "Reject all cannot keep a candidate",
        )?,
        Action::Revise => check(
            !d.feedback.trim().is_empty() || !d.preserve.is_empty(),
            "Specify revisions or elements to preserve",
        )?,
    }
    let time = now();
    tx.execute(
        "UPDATE reviews SET result=?,decided=? WHERE id=? AND result IS NULL",
        params![result.to_string(), time, d.review_id],
    )?;
    let (status, winner, step) = if d.decision == Action::Select {
        ("finalized", d.base_candidate, 0)
    } else {
        ("revising", None, 1)
    };
    if tx.execute("UPDATE sessions SET updated=?,state=?,winner=?,round=round+?,revision=revision+1 WHERE id=? AND round=? AND state='pending'",
        params![time,status,winner,step,r["session_id"].as_str(),r["round"].as_u64()])?!=1{return Err(conflict("Stale review"))}
    crate::feedback::capture_review(&tx, &d.review_id, d.aspect.as_deref().unwrap_or("overall"))?;
    let out = get(&tx, &d.review_id)?;
    tx.commit()?;
    Ok(out)
}
pub fn delete(c: &Connection, sid: &str) -> Result<Value> {
    if c.prepare(
        "SELECT 1 FROM preferences p JOIN reviews r ON r.id=p.review_id WHERE r.session_id=?",
    )?
    .exists([sid])?
    {
        return Err(conflict(
            "Session is evidence for a preference. Resolve that link first.",
        ));
    }
    if c.execute("DELETE FROM sessions WHERE id=?", [sid])? == 0 {
        return Err(Error::Missing("session".into()));
    }
    Ok(json!({"deleted":sid}))
}
