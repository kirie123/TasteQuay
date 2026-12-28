//! Project-scoped feedback. A recorded choice is never an active preference.
use crate::{
    assets::{digest, Artifact},
    check, conflict, field, id, key, many, now, one, page, Access, Error, Result,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub project: String,
    /// Omit for status. Changes require native approval or the owner CLI.
    pub mode: Option<String>,
}
pub fn validate_capture(a: &Capture) -> Result<()> {
    key(&a.project, "project", false)?;
    check(
        matches!(
            a.mode.as_deref(),
            None | Some("off" | "feedback" | "artifacts")
        ),
        "Expected off, feedback or artifacts",
    )
}
pub(crate) fn mode(c: &Connection, project: &str) -> Result<String> {
    Ok(c.query_row(
        "SELECT mode FROM capture_settings WHERE project=?",
        [project],
        |r| r.get(0),
    )
    .optional()?
    .unwrap_or_else(|| "off".into()))
}
pub fn capture(c: &Connection, a: Capture, access: &Access) -> Result<Value> {
    validate_capture(&a)?;
    if let Some(next) = &a.mode {
        if !access.owner {
            return Err(Error::Forbidden(
                "Changing capture requires human approval".into(),
            ));
        }
        if next == "off" {
            c.execute("DELETE FROM capture_settings WHERE project=?", [&a.project])?;
        } else {
            c.execute("INSERT INTO capture_settings(project,mode) VALUES(?,?) ON CONFLICT(project) DO UPDATE SET mode=excluded.mode",params![a.project,next])?;
        }
    }
    Ok(json!({"project":a.project,"capture":mode(c,&a.project)?}))
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Feedback {
    Observe {
        project: String,
        artifact_type: String,
        aspect: String,
        user_reply: String,
        #[serde(default)]
        hypothesis: String,
        #[serde(default)]
        audience: String,
        #[serde(default)]
        channel: String,
        event_id: Option<String>,
        parent_id: Option<String>,
        artifact: Option<Artifact>,
    },
    Revise {
        observation_id: String,
        change: String,
        artifact: Option<Artifact>,
    },
    List {
        project: String,
        artifact_type: Option<String>,
        aspect: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    },
    Get {
        observation_id: String,
    },
    Distill {
        project: String,
        artifact_type: String,
        #[serde(default)]
        audience: String,
        #[serde(default)]
        channel: String,
        aspect: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    },
    Remove {
        observation_id: String,
    },
}
const ROW:&str="json_object('observation_id',id,'project',project,'artifact_type',kind,'audience',audience,'channel',channel,
    'aspect',aspect,'user_reply',user_reply,'hypothesis',hypothesis,'parent_id',parent_id,'review_id',review_id,
    'asset_id',original,'revised_asset_id',revised,'change',change_note,'created',created,'revised_at',revised_at,'status','unconfirmed')";
pub fn get(c: &Connection, oid: &str) -> Result<Value> {
    one(
        c,
        &format!("SELECT {ROW} FROM observations WHERE id=?"),
        [oid],
        "observation",
    )
}
fn permission(c: &Connection, project: &str, art: bool) -> Result<()> {
    let setting = mode(c, project)?;
    if setting == "off" {
        return Err(Error::Forbidden(
            "Feedback capture is off for this project".into(),
        ));
    }
    if art && setting != "artifacts" {
        return Err(Error::Forbidden(
            "This project permits feedback text only".into(),
        ));
    }
    Ok(())
}
fn paged(mut rows: Vec<Value>, n: u32) -> Value {
    let more = rows.len() > n as usize;
    rows.truncate(n as usize);
    json!({"items":rows,"more":more})
}

pub fn execute(c: &mut Connection, a: Feedback, access: &Access) -> Result<Value> {
    match a {
        Feedback::Observe {
            project,
            artifact_type,
            aspect,
            user_reply,
            hypothesis,
            audience,
            channel,
            event_id,
            parent_id,
            artifact,
        } => {
            key(&project, "project", false)?;
            key(&artifact_type, "artifact_type", true)?;
            key(&aspect, "aspect", true)?;
            key(&audience, "audience", false)?;
            key(&channel, "channel", false)?;
            if let Some(e) = &event_id {
                key(e, "event_id", true)?;
            }
            field(&user_reply, "user_reply", 2048, true)?;
            field(&hypothesis, "hypothesis", 512, false)?;
            permission(c, &project, artifact.is_some())?;
            let asset = artifact.map(|v| v.prepare(access)).transpose()?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            permission(&tx, &project, asset.is_some())?;
            let mut original = asset.as_ref().map(|v| v.id.clone());
            let mut root = None;
            if let Some(parent) = &parent_id {
                let prior = get(&tx, parent)?;
                check(
                    prior["project"] == project
                        && prior["artifact_type"] == artifact_type
                        && prior["audience"] == audience
                        && prior["channel"] == channel
                        && prior["change"].is_string(),
                    "Parent must be a revised observation in the same scope",
                )?;
                root = Some(tx.query_row(
                    "SELECT origin FROM observations WHERE id=?",
                    [parent],
                    |r| r.get::<_, String>(0),
                )?);
                if let Some(after) = prior["revised_asset_id"].as_str() {
                    check(
                        original.as_deref().is_none_or(|v| v == after),
                        "Original differs from parent revision",
                    )?;
                    if mode(&tx, &project)? == "artifacts" {
                        original = Some(after.to_owned());
                    }
                }
            }
            let event = match event_id {
                Some(e) => format!("event:{e}"),
                None => digest(
                    json!([
                        artifact_type,
                        aspect,
                        user_reply,
                        audience,
                        channel,
                        parent_id,
                        original
                    ])
                    .to_string()
                    .as_bytes(),
                ),
            };
            let existing: Option<String> = tx
                .query_row(
                    "SELECT id FROM observations WHERE project=? AND event_key=?",
                    params![project, event],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(oid) = existing {
                let old = get(&tx, &oid)?;
                if old["artifact_type"] == artifact_type
                    && old["aspect"] == aspect
                    && old["user_reply"] == user_reply
                    && old["hypothesis"] == hypothesis
                    && old["audience"] == audience
                    && old["channel"] == channel
                    && old["parent_id"] == json!(parent_id)
                    && old["asset_id"] == json!(original)
                {
                    return Ok(old);
                }
                return Err(conflict("Event already has different feedback"));
            }
            if let Some(v) = asset {
                v.insert(&tx)?;
            }
            let oid = id("obs");
            let origin = root
                .or_else(|| original.clone())
                .unwrap_or_else(|| oid.clone());
            tx.execute("INSERT INTO observations(id,project,kind,audience,channel,aspect,user_reply,hypothesis,event_key,parent_id,original,created,origin)
                VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",params![oid,project,artifact_type,audience,channel,aspect,user_reply,hypothesis,event,parent_id,original,now(),origin])?;
            let out = get(&tx, &oid)?;
            tx.commit()?;
            Ok(out)
        }
        Feedback::Revise {
            observation_id,
            change,
            artifact,
        } => {
            field(&change, "change", 1024, true)?;
            let project: String = c
                .query_row(
                    "SELECT project FROM observations WHERE id=?",
                    [&observation_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(|| Error::Missing("observation".into()))?;
            permission(c, &project, artifact.is_some())?;
            let asset = artifact.map(|v| v.prepare(access)).transpose()?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            permission(&tx, &project, asset.is_some())?;
            let before = get(&tx, &observation_id)?;
            let after = asset.as_ref().map(|v| &v.id);
            if !before["change"].is_null() {
                if before["change"] == change && before["revised_asset_id"] == json!(after) {
                    return Ok(before);
                }
                return Err(conflict(
                    "Revision already recorded. Link new feedback using parent_id.",
                ));
            }
            if let Some(v) = &asset {
                check(
                    before["asset_id"] != v.id,
                    "Revision must differ from the original",
                )?;
                v.insert(&tx)?;
            }
            tx.execute(
                "UPDATE observations SET change_note=?, revised=?, revised_at=? WHERE id=?",
                params![change, after, now(), observation_id],
            )?;
            let out = get(&tx, &observation_id)?;
            tx.commit()?;
            Ok(out)
        }
        Feedback::Get { observation_id } => get(c, &observation_id),
        Feedback::List {
            project,
            artifact_type,
            aspect,
            limit,
            offset,
        } => {
            key(&project, "project", false)?;
            let (n, o) = page(limit, offset)?;
            let rows = many(
                c,
                &format!(
                    "SELECT {ROW} FROM observations WHERE project=?1 AND (?2 IS NULL OR kind=?2)
                AND (?3 IS NULL OR aspect=?3) ORDER BY seq DESC LIMIT ?4 OFFSET ?5"
                ),
                params![project, artifact_type, aspect, n + 1, o],
            )?;
            Ok(paged(rows, n))
        }
        Feedback::Distill {
            project,
            artifact_type,
            audience,
            channel,
            aspect,
            limit,
            offset,
        } => {
            key(&project, "project", false)?;
            key(&artifact_type, "artifact_type", true)?;
            key(&audience, "audience", false)?;
            key(&channel, "channel", false)?;
            let (n, o) = page(limit, offset)?;
            // Frequency shows recurrence, never polarity. Return one example per root.
            let tx = c.transaction()?;
            let mut rows=many(&tx,"SELECT json_object('aspect',aspect,'count',count(DISTINCT origin),'status','unconfirmed')
                FROM observations WHERE project=?1 AND kind=?2 AND audience=?3 AND channel=?4 AND (?5 IS NULL OR aspect=?5)
                GROUP BY aspect HAVING count(DISTINCT origin)>=2 ORDER BY max(seq) DESC LIMIT ?6 OFFSET ?7",
                params![project,artifact_type,audience,channel,aspect,n+1,o])?;
            for row in rows.iter_mut().take(n as usize) {
                let ids=many(&tx,"SELECT json_quote(id) FROM observations WHERE seq IN (
                    SELECT max(seq) FROM observations WHERE project=? AND kind=? AND audience=? AND channel=? AND aspect=?
                    GROUP BY origin ORDER BY max(seq) DESC LIMIT 8) ORDER BY seq DESC",
                    params![project,artifact_type,audience,channel,row["aspect"].as_str()])?;
                row["observation_ids"] = json!(ids);
            }
            Ok(paged(rows, n))
        }
        Feedback::Remove { observation_id } => {
            access.require_delete()?;
            if c.execute("DELETE FROM observations WHERE id=?", [&observation_id])? == 0 {
                return Err(Error::Missing("observation".into()));
            }
            Ok(json!({"removed":observation_id}))
        }
    }
}

/// Part of the original write transaction. Retrying a vote cannot backfill old decisions.
pub fn capture_review(c: &Connection, rid: &str, aspect: &str) -> Result<()> {
    key(aspect, "aspect", true)?;
    c.execute("INSERT INTO observations(id,project,kind,audience,channel,aspect,user_reply,hypothesis,event_key,review_id,created,origin)
        SELECT ?1,s.project,s.kind,json_extract(s.brief,'$.audience'),json_extract(s.brief,'$.channel'),?2,
        json_extract(r.result,'$.user_reply'),'','review:'||r.id,r.id,r.decided,s.id
        FROM reviews r JOIN sessions s ON s.id=r.session_id JOIN capture_settings cfg ON cfg.project=s.project
        WHERE r.id=?3 AND r.result IS NOT NULL",params![id("obs"),aspect,rid])?;
    Ok(())
}

pub fn link(c: &Connection, pid: &str, ids: &[String]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    check(
        (2..=8).contains(&ids.len()),
        "Use two to eight independent observations",
    )?;
    let mut roots = HashSet::new();
    for oid in ids {
        let root:Option<String>=c.query_row("SELECT o.origin FROM observations o JOIN preferences p ON p.id=?1
            WHERE o.id=?2 AND o.project=p.project AND o.kind=p.kind AND o.audience=p.audience AND o.channel=p.channel
            AND o.aspect=p.aspect",params![pid,oid],|r|r.get(0)).optional()?;
        check(
            root.is_some() && roots.insert(root),
            "Observations must match the exact scope and come from distinct drafts or sessions",
        )?;
        c.execute(
            "INSERT INTO evidence(preference_id,observation_id) VALUES(?,?)",
            params![pid, oid],
        )?;
    }
    Ok(())
}
pub fn recent(c: &Connection, a: &crate::knowledge::Recall, limit: usize) -> Result<Vec<Value>> {
    let sql = format!(
        "SELECT {ROW} FROM observations WHERE project=? AND kind=? AND audience=? AND channel=?
        AND aspect NOT IN (SELECT value FROM json_each(?)) ORDER BY seq DESC LIMIT ?"
    );
    many(
        c,
        &sql,
        params![
            a.project,
            a.artifact_type,
            a.audience,
            a.channel,
            json!(a.skip_aspects).to_string(),
            limit
        ],
    )
}
