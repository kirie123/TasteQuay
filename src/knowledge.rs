//! Explicitly scoped, evidence-backed rules. There is no learning side effect on a vote.
use crate::{
    assets::{self, Artifact},
    check, field, id, key, many, now, one, page,
    sessions::Mark,
    Access, Error, Result,
};
use rusqlite::{params, Connection, TransactionBehavior};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reference {
    Add {
        /// Empty string deliberately selects the personal library.
        project: String,
        artifact_type: String,
        title: String,
        artifact: Artifact,
        #[serde(default)]
        source: String,
        #[serde(default)]
        notes: String,
        #[serde(default)]
        tags: Vec<String>,
        mark: Option<Box<Mark>>,
        embedding: Option<crate::similarity::Embedding>,
    },
    Similar {
        project: String,
        artifact_type: String,
        reference_id: Option<String>,
        embedding: Option<crate::similarity::Embedding>,
        limit: Option<u32>,
        offset: Option<u32>,
    },
    Search {
        /// Search personal plus this project. Omit to search personal only.
        project: Option<String>,
        artifact_type: Option<String>,
        query: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    },
    Get {
        reference_id: String,
    },
    Annotate {
        reference_id: String,
        mark: Mark,
    },
    Preview {
        asset_id: String,
    },
    Remove {
        reference_id: String,
    },
}

fn cjk(ch: char) -> bool {
    matches!(ch as u32, 0x3400..=0x9fff|0x3040..=0x30ff|0xac00..=0xd7af|0x20000..=0x323af)
}
// FTS5 unicode61 has no Chinese word segmenter. Store overlapping CJK pairs.
// Quoted, bounded OR terms keep operator-like input out of the query grammar.
fn terms(input: &str, query: bool) -> String {
    let mut all = Vec::new();
    let mut word = String::new();
    let mut han = String::new();
    let flush = |han: &mut String, all: &mut Vec<String>| {
        let chars: Vec<char> = han.chars().collect();
        if !query || chars.len() == 1 {
            all.extend(chars.iter().map(char::to_string));
        }
        all.extend(chars.windows(2).map(|pair| pair.iter().collect()));
        han.clear();
    };
    for c in input.nfkc().flat_map(char::to_lowercase).chain([' ']) {
        if cjk(c) {
            if !word.is_empty() {
                all.push(std::mem::take(&mut word))
            }
            han.push(c);
        } else {
            if !han.is_empty() {
                flush(&mut han, &mut all)
            }
            if c.is_alphanumeric() {
                word.push(c)
            } else if !word.is_empty() {
                all.push(std::mem::take(&mut word))
            }
        }
    }
    if query {
        let mut seen = HashSet::new();
        all.into_iter()
            .filter(|w| seen.insert(w.clone()))
            .take(32)
            .map(|w| format!("\"{w}\""))
            .collect::<Vec<_>>()
            .join(" OR ")
    } else {
        all.join(" ")
    }
}
const REF: &str =
    "json_object('reference_id',r.id,'project',r.project,'artifact_type',r.kind,'title',r.title,
    'asset_id',r.asset_id,'source',r.source,'notes',r.notes,'tags',json(r.tags),'created',r.created,
    'mime',a.mime,'width',a.width,'height',a.height,'bytes',a.bytes,
    'annotation_count',(SELECT count(*) FROM annotations WHERE ref_id=r.id))";
pub(crate) fn ref_header(c: &Connection, rid: &str) -> Result<Value> {
    one(
        c,
        &format!("SELECT {REF} FROM refs r JOIN assets a ON a.id=r.asset_id WHERE r.id=?"),
        [rid],
        "reference",
    )
}
pub(crate) fn get_ref(c: &Connection, rid: &str) -> Result<Value> {
    let mut item = ref_header(c, rid)?;
    item["annotations"]=json!(many(c,"SELECT json_object('mark',json(detail),'created',created) FROM annotations WHERE ref_id=? ORDER BY id",[rid])?);
    Ok(item)
}
fn index(c: &Connection, rid: &str) -> Result<()> {
    let row=c.query_row("SELECT rowid,title||' '||notes||' '||tags||' '||coalesce(
        (SELECT group_concat(detail,' ') FROM annotations WHERE ref_id=refs.id),'') FROM refs WHERE id=?",
        [rid],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?)))?;
    c.execute("DELETE FROM ref_search WHERE rowid=?", [row.0])?;
    c.execute(
        "INSERT INTO ref_search(rowid,terms) VALUES(?,?)",
        params![row.0, terms(&row.1, false)],
    )?;
    Ok(())
}
/// The family of "web/landing" is explicitly named "web/*". Plain keys
/// never match another type just because its name happens to be similar.
pub(crate) fn family(kind: &str) -> String {
    match kind.rsplit_once('/') {
        Some((parent, child)) if !parent.is_empty() && !child.is_empty() => format!("{parent}/*"),
        _ => "*".to_owned(),
    }
}
fn search(
    c: &Connection,
    project: &str,
    kind: &str,
    q: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<Value>> {
    key(project, "project", false)?;
    key(kind, "artifact_type", false)?;
    field(q, "query", 2048, false)?;
    let term = terms(q, true);
    if !q.trim().is_empty() && term.is_empty() {
        return Ok(vec![]);
    }
    // Rank bare reference keys first. Joining the blob table for every keyword
    // match defeats the page size limit when a common term matches thousands.
    let (from, filter, rank) = if term.is_empty() {
        ("refs r", "?3=''", "0.0")
    } else {
        (
            "ref_search f CROSS JOIN refs r ON r.seq=f.rowid",
            "ref_search MATCH ?3",
            "f.rank",
        )
    };
    let sql = format!(
        "WITH hits AS MATERIALIZED (
        SELECT r.seq,r.project=?1 AS local,{rank} AS score,r.created,r.id FROM {from}
        WHERE r.project IN ('',?1) AND (?2='' OR r.kind IN ('*',?2,?6)) AND {filter}
        ORDER BY local DESC,score,r.created DESC,r.id DESC LIMIT ?4 OFFSET ?5
    ) SELECT {REF} FROM hits h JOIN refs r ON r.seq=h.seq JOIN assets a ON a.id=r.asset_id
        ORDER BY h.local DESC,h.score,h.created DESC,h.id DESC"
    );
    many(
        c,
        &sql,
        params![project, kind, term, limit, offset, family(kind)],
    )
}
pub fn references(c: &mut Connection, a: Reference, access: &Access) -> Result<Value> {
    match a {
        Reference::Add {
            project,
            artifact_type,
            title,
            artifact,
            source,
            notes,
            tags,
            mark,
            embedding,
        } => {
            key(&project, "project", false)?;
            key(&artifact_type, "artifact_type", true)?;
            field(&title, "title", 160, true)?;
            field(&source, "source", 1024, false)?;
            field(&notes, "notes", 2048, false)?;
            check(tags.len() <= 24, "Too many tags")?;
            for t in &tags {
                key(t, "tag", true)?;
            }
            let asset = artifact.prepare(access)?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            asset.insert(&tx)?;
            let rid = id("ref");
            tx.execute("INSERT INTO refs(id,project,kind,title,source,notes,tags,asset_id,created) VALUES(?,?,?,?,?,?,?,?,?)",
                params![rid,project,artifact_type,title,source,notes,json!(tags).to_string(),asset.id,now()])?;
            if let Some(mark) = mark {
                mark.validate()?;
                field(&mark.note, "note", 512, true)?;
                tx.execute(
                    "INSERT INTO annotations(ref_id,detail,created) VALUES(?,?,?)",
                    params![rid, json!(mark).to_string(), now()],
                )?;
            }
            if let Some(embedding) = embedding {
                crate::similarity::insert(&tx, &rid, embedding)?;
            }
            index(&tx, &rid)?;
            let out = get_ref(&tx, &rid)?;
            tx.commit()?;
            Ok(out)
        }
        Reference::Similar {
            project,
            artifact_type,
            reference_id,
            embedding,
            limit,
            offset,
        } => {
            let tx = c.transaction()?;
            crate::similarity::similar(
                &tx,
                &project,
                &artifact_type,
                reference_id,
                embedding,
                page(limit, offset)?,
            )
        }
        Reference::Annotate {
            reference_id: rid,
            mark,
        } => {
            mark.validate()?;
            field(&mark.note, "note", 512, true)?;
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let reference = get_ref(&tx, &rid)?;
            check(
                reference["annotation_count"].as_u64().unwrap() < 48,
                "Maximum 48 annotations",
            )?;
            tx.execute(
                "INSERT INTO annotations(ref_id,detail,created) VALUES(?,?,?)",
                params![rid, json!(mark).to_string(), now()],
            )?;
            index(&tx, &rid)?;
            let out = get_ref(&tx, &rid)?;
            tx.commit()?;
            Ok(out)
        }
        Reference::Remove { reference_id } => {
            access.require_delete()?;
            if c.execute("DELETE FROM refs WHERE id=?", [&reference_id])? == 0 {
                return Err(Error::Missing("reference".into()));
            }
            Ok(json!({"removed":reference_id}))
        }
        Reference::Get { reference_id } => get_ref(c, &reference_id),
        Reference::Preview { asset_id } => assets::preview(c, &asset_id),
        Reference::Search {
            project,
            artifact_type,
            query,
            limit,
            offset,
        } => {
            let (n, o) = page(limit, offset)?;
            let mut items = search(
                c,
                project.as_deref().unwrap_or(""),
                artifact_type.as_deref().unwrap_or(""),
                query.as_deref().unwrap_or(""),
                n + 1,
                o,
            )?;
            let more = items.len() > n as usize;
            items.truncate(n as usize);
            Ok(json!({"items":items,"more":more}))
        }
    }
}
#[derive(Deserialize, Serialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum Polarity {
    #[default]
    Prefer,
    Avoid,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Learn {
    /// Project name. An explicit empty string means personal.
    pub project: String,
    /// Use * only for cross-format rules.
    pub artifact_type: String,
    pub aspect: String,
    pub rule: String,
    pub reason: String,
    #[serde(default)]
    pub exceptions: String,
    #[serde(default)]
    pub audience: String,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub polarity: Polarity,
    /// Optional evidence. Must already be decided.
    pub review_id: Option<String>,
    /// Separate drafts in this exact scope, never raw guesses.
    #[serde(default)]
    pub observation_ids: Vec<String>,
    /// Inclusive UTC calendar date, YYYY-MM-DD.
    pub valid_until: Option<String>,
    /// Active rule in the exact same scope to retire only on approval.
    pub supersedes: Option<String>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleId {
    pub preference_id: String,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Filter by exact project (empty selects personal rules).
    pub project: Option<String>,
    pub state: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}
const PREF:&str="json_object('preference_id',id,'project',project,'artifact_type',kind,'aspect',aspect,'rule',rule,
    'reason',reason,'exceptions',exceptions,'audience',audience,'channel',channel,'polarity',polarity,
    'review_id',review_id,'valid_until',valid_until,'retired_by',retired_by,'supersedes',supersedes,
    'status',CASE WHEN retired_by IS NOT NULL THEN 'retired' WHEN valid_until<date('now') THEN 'expired' ELSE state END,
    'created',created,'confirmed',confirmed)";
pub(crate) fn rule(c: &Connection, pid: &str) -> Result<Value> {
    let mut p = one(
        c,
        &format!("SELECT {PREF} FROM preferences WHERE id=?"),
        [pid],
        "preference",
    )?;
    let ids=many(c,"SELECT json_quote(observation_id) FROM evidence WHERE preference_id=? ORDER BY observation_id",[pid])?;
    if !ids.is_empty() {
        p["observation_ids"] = json!(ids);
    }
    Ok(p)
}
pub fn learn(c: &Connection, a: Learn) -> Result<Value> {
    key(&a.project, "project", false)?;
    key(&a.artifact_type, "artifact_type", true)?;
    key(&a.aspect, "aspect", true)?;
    key(&a.audience, "audience", false)?;
    key(&a.channel, "channel", false)?;
    field(&a.rule, "rule", 512, true)?;
    field(&a.reason, "reason", 1024, true)?;
    field(&a.exceptions, "exceptions", 512, false)?;
    if let Some(ref rid) = a.review_id {
        check(
            c.prepare(
                "SELECT 1 FROM reviews r JOIN sessions s ON r.session_id=s.id
             WHERE r.id=?1 AND r.result IS NOT NULL AND (?2='' OR s.project=?2)",
            )?
            .exists(params![rid, a.project])?,
            "Review must be decided and match the project",
        )?;
    }
    if let Some(until) = &a.valid_until {
        let date = chrono::NaiveDate::parse_from_str(until, "%Y-%m-%d")
            .map_err(|_| crate::invalid("Expected valid_until YYYY-MM-DD"))?;
        check(
            date.to_string() == *until
                && until.len() == 10
                && date >= chrono::Utc::now().date_naive(),
            "Use today or a future date in YYYY-MM-DD",
        )?;
    }
    if let Some(pid) = &a.supersedes {
        check(c.prepare("SELECT 1 FROM active_rules WHERE id=? AND project=? AND kind=? AND audience=? AND channel=? AND aspect=?")?
            .exists(params![pid,a.project,a.artifact_type,a.audience,a.channel,a.aspect])?,"Replacement must name an active rule in the same scope and aspect")?;
    }
    let pid = id("pref");
    c.execute("INSERT INTO preferences(id,project,kind,aspect,rule,reason,exceptions,audience,channel,polarity,review_id,state,created,valid_until,supersedes)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,'proposed',?,?,?)",params![pid,a.project,a.artifact_type,a.aspect,a.rule,a.reason,a.exceptions,a.audience,a.channel,
            json!(a.polarity).as_str(),a.review_id,now(),a.valid_until,a.supersedes])?;
    crate::feedback::link(c, &pid, &a.observation_ids)?;
    rule(c, &pid)
}
pub fn confirm(c: &Connection, pid: &str) -> Result<Value> {
    let p = rule(c, pid)?;
    if p["status"] == "confirmed" {
        return Ok(p);
    }
    check(
        p["status"] == "proposed",
        "Expired or retired rules cannot be activated",
    )?;
    if let Some(old) = p["supersedes"].as_str() {
        let n=c.execute("UPDATE preferences SET retired_by=? WHERE id=? AND id IN (SELECT id FROM active_rules)",params![pid,old])?;
        if n != 1 {
            return Err(crate::conflict(
                "The rule to replace changed or expired. Review the proposal again.",
            ));
        }
    }
    let terms = terms(
        &format!("{} {} {}", p["aspect"], p["rule"], p["reason"]),
        false,
    );
    c.execute(
        "INSERT INTO pref_search(rowid,terms) SELECT seq,? FROM preferences WHERE id=?",
        params![terms, pid],
    )?;
    c.execute(
        "UPDATE preferences SET state='confirmed',confirmed=? WHERE id=?",
        params![now(), pid],
    )?;
    rule(c, pid)
}
pub fn forget(c: &Connection, pid: &str) -> Result<Value> {
    if c.execute("DELETE FROM preferences WHERE id=?", [pid])? == 0 {
        return Err(Error::Missing("preference".into()));
    }
    Ok(json!({"forgotten":pid}))
}
pub fn rules(c: &Connection, a: Rules) -> Result<Value> {
    let (n, o) = page(a.limit, a.offset)?;
    check(
        matches!(
            a.state.as_deref(),
            None | Some("proposed" | "confirmed" | "retired" | "expired")
        ),
        "Invalid preference state",
    )?;
    let mut items = many(
        c,
        &format!(
            "SELECT {PREF} FROM preferences WHERE (?1 IS NULL OR CASE WHEN retired_by IS NOT NULL THEN 'retired' WHEN valid_until<date('now') THEN 'expired' ELSE state END=?1) AND (?4 IS NULL OR project=?4)
        ORDER BY (state='proposed') DESC,created DESC,id DESC LIMIT ?2 OFFSET ?3"
        ),
        params![a.state, n + 1, o, a.project],
    )?;
    let more = items.len() > n as usize;
    items.truncate(n as usize);
    Ok(json!({"items":items,"more":more}))
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recall {
    #[serde(default)]
    pub project: String,
    pub artifact_type: String,
    /// Describes the brief for reference search. Prefer a few identifying keywords.
    #[serde(default)]
    pub task: String,
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub audience: String,
    /// Aspects specified by the current brief override saved preferences.
    #[serde(default)]
    pub skip_aspects: Vec<String>,
    /// Only for explicit history. Unconfirmed quotes are never rules.
    #[serde(default)]
    pub include_observations: bool,
    /// Total records, default 8. At most 24.
    pub limit: Option<u32>,
    /// Conservative UTF-8 byte budget for the compact JSON result (512..32000).
    pub byte_budget: Option<u32>,
}
/// Rank once for both transports. Apply the byte ceiling to the representation
/// actually sent to the client, never to hidden notes or other source fields.
pub(crate) struct Matches {
    pub items: Vec<(&'static str, Value)>,
    pub truncated: bool,
}
pub(crate) fn matches(c: &Connection, a: &Recall, limit: usize) -> Result<Matches> {
    key(&a.artifact_type, "artifact_type", true)?;
    key(&a.project, "project", false)?;
    key(&a.channel, "channel", false)?;
    key(&a.audience, "audience", false)?;
    check(a.skip_aspects.len() <= 64, "Too many skipped aspects")?;
    field(&a.task, "task", 2048, false)?;
    for aspect in &a.skip_aspects {
        key(aspect, "aspect", true)?;
    }
    let query = terms(&a.task, true);
    let hit = if query.is_empty() {
        "?5=''"
    } else {
        "seq IN (SELECT rowid FROM pref_search WHERE pref_search MATCH ?5)"
    };
    let sql=format!("WITH ranked AS MATERIALIZED (
        SELECT seq,(project=?1) AS project_match,(CASE WHEN kind=?2 THEN 2 WHEN kind='*' THEN 0 ELSE 1 END) AS kind_match,
        (audience!='')+(channel!='') AS specificity,{hit} AS relevant,confirmed,id
        FROM active_rules WHERE project IN ('',?1) AND kind IN ('*',?2,?6) AND audience IN ('',?3) AND channel IN ('',?4)
        ORDER BY project_match DESC,kind_match DESC,specificity DESC,relevant DESC,confirmed DESC,id DESC LIMIT 201)
        SELECT {PREF} FROM ranked JOIN preferences USING(seq,confirmed,id)
        ORDER BY project_match DESC,kind_match DESC,specificity DESC,relevant DESC,confirmed DESC,id DESC");
    let candidates = many(
        c,
        &sql,
        params![
            a.project,
            a.artifact_type,
            a.audience,
            a.channel,
            query,
            family(&a.artifact_type)
        ],
    )?;
    let truncated = candidates.len() > 200;
    let mut prefs = Vec::new();
    let mut levels = HashMap::new();
    let mut conflicts = HashSet::new();
    for p in candidates.into_iter().take(200) {
        let asp = p["aspect"].as_str().unwrap().to_owned();
        if a.skip_aspects.contains(&asp) {
            continue;
        }
        let level = (
            p["project"] != "",
            if p["artifact_type"] == a.artifact_type {
                2
            } else if p["artifact_type"] == "*" {
                0
            } else {
                1
            },
            u8::from(p["audience"] != "") + u8::from(p["channel"] != ""),
        );
        if let Some(old) = levels.get(&asp) {
            if *old != level {
                continue;
            }
            conflicts.insert(asp.clone());
        } else {
            levels.insert(asp, level);
        }
        prefs.push(p);
    }
    let refs = search(
        c,
        &a.project,
        &a.artifact_type,
        &a.task,
        limit as u32 + 1,
        0,
    )?;
    // Evidence is opt-in. Interleave it before references so large collections
    // cannot starve requested feedback. A confirmed rule still gets first place.
    let observations = if a.include_observations {
        crate::feedback::recent(c, a, limit + 1)?
    } else {
        vec![]
    };
    let mut items = Vec::with_capacity(limit);
    for i in 0..prefs.len().max(refs.len()).max(observations.len()) {
        for (group, maybe) in [
            ("preferences", prefs.get(i)),
            ("observations", observations.get(i)),
            ("references", refs.get(i)),
        ] {
            if let Some(item) = maybe {
                if items.len() == limit {
                    return Ok(Matches {
                        items,
                        truncated: true,
                    });
                }
                let mut item = item.clone();
                if group == "preferences" && conflicts.contains(item["aspect"].as_str().unwrap()) {
                    item["check_overlap"] = json!(true);
                }
                items.push((group, item));
            }
        }
    }
    Ok(Matches { items, truncated })
}
/// Explain a true miss without exposing titles, rejected drafts, pending rules
/// or data from other projects. The existence probes use the scope indexes.
pub(crate) fn recall_result(c: &Connection, a: &Recall, page: &Matches) -> Result<Value> {
    let mut out = json!({"preferences":[],"references":[],"truncated":page.truncated});
    let capture = crate::feedback::mode(c, &a.project)?;
    if capture != "off" {
        out["capture"] = json!(capture);
    }
    if a.include_observations {
        out["observations"] = json!([]);
    }
    if !page.items.is_empty() || page.truncated {
        return Ok(out);
    }
    let (rules, refs, any): (bool,bool,bool) = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM active_rules WHERE project IN ('',?1) AND kind IN ('*',?2,?3)),
                EXISTS(SELECT 1 FROM refs WHERE project IN ('',?1) AND kind IN ('*',?2,?3)),
                EXISTS(SELECT 1 FROM active_rules WHERE project IN ('',?1))
                OR EXISTS(SELECT 1 FROM refs WHERE project IN ('',?1))",
        params![a.project,a.artifact_type,family(&a.artifact_type)], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?))
    )?;
    out["miss"] = if refs {
        json!({"reason":"reference_terms","next":"Retry once with shorter task keywords. Keep scope and overrides."})
    } else if rules {
        json!({"reason":"scope_or_overrides","next":"Keep audience, channel and exclusions. Follow the brief."})
    } else if any {
        json!({"reason":"other_types","next":"Retry only a known type synonym. Keep other filters."})
    } else {
        json!({"reason":"no_scoped_material","next":"Use the brief. No saved style applies. Check capture before recording feedback."})
    };
    Ok(out)
}
pub fn recall(c: &Connection, a: Recall) -> Result<Value> {
    let limit = a.limit.unwrap_or(8) as usize;
    let budget = a.byte_budget.unwrap_or(6000) as usize;
    check(
        (512..=32000).contains(&budget) && (1..=24).contains(&limit),
        "Invalid byte_budget or limit",
    )?;
    let page = matches(c, &a, limit)?;
    let mut out = recall_result(c, &a, &page)?;
    for (group, item) in page.items {
        out[group].as_array_mut().unwrap().push(item);
        if serde_json::to_vec(&out)?.len() > budget {
            out[group].as_array_mut().unwrap().pop();
            out["truncated"] = json!(true);
        }
    }
    Ok(out)
}
