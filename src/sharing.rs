//! Owner-only portable style packs. Include active rule wording and constraints,
//! never feedback, projects, notes, source IDs, file paths, embeddings or approvals.
use crate::{check, conflict, invalid, key, knowledge, many, Result, Store};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

const FORMAT: &str = "tastequay-style-v1";
const COUNT: usize = 256;
const MAX: u64 = 4 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    format: String,
    rules: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    artifact_type: String,
    aspect: String,
    rule: String,
    exceptions: String,
    audience: String,
    channel: String,
    polarity: knowledge::Polarity,
    valid_until: Option<String>,
}
impl Store {
    pub fn export_style(&self, project: &str, path: &Path) -> Result<Value> {
        key(project, "project", false)?;
        let c = self.connection()?;
        let rules=many(&c,"SELECT json_object('artifact_type',kind,'aspect',aspect,'rule',rule,'exceptions',exceptions,'audience',audience,
            'channel',channel,'polarity',polarity,'valid_until',valid_until) FROM active_rules WHERE project=? ORDER BY seq LIMIT 257",[project])?;
        check(
            !rules.is_empty() && rules.len() <= COUNT,
            "Export requires 1..256 active rules in this exact project",
        )?;
        let bytes = serde_json::to_vec_pretty(&json!({"format":FORMAT,"rules":rules}))?;
        check(bytes.len() as u64 <= MAX, "Style pack exceeds 4 MiB")?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(&bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(json!({"rules":rules.len(),"path":path}))
    }
    pub fn import_style(&self, project: &str, path: &Path) -> Result<Value> {
        key(project, "project", false)?;
        let mut bytes = vec![];
        let file = File::open(path)?;
        check(file.metadata()?.is_file(), "Expected a regular file")?;
        file.take(MAX + 1).read_to_end(&mut bytes)?;
        check(bytes.len() as u64 <= MAX, "Style pack exceeds 4 MiB")?;
        let pack: Pack =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(&bytes))?;
        if pack.format != FORMAT || pack.rules.is_empty() || pack.rules.len() > COUNT {
            return Err(invalid("Invalid style pack format or count"));
        }
        let mut c = self.connection()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut proposed = vec![];
        let mut duplicates = 0;
        for e in pack.rules {
            let existing:Option<(String,Option<String>)>=tx.query_row("SELECT exceptions,valid_until FROM preferences WHERE
                project=? AND kind=? AND aspect=? AND rule=? AND audience=? AND channel=? AND polarity=?",
                params![project,e.artifact_type,e.aspect,e.rule,e.audience,e.channel,json!(e.polarity).as_str()],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
            if let Some((ex, date)) = existing {
                if ex != e.exceptions || date != e.valid_until {
                    return Err(conflict(
                        "A rule with different exceptions or validity exists",
                    ));
                }
                duplicates += 1;
                continue;
            }
            let row = knowledge::learn(
                &tx,
                knowledge::Learn {
                    project: project.to_owned(),
                    artifact_type: e.artifact_type,
                    rule: e.rule,
                    aspect: e.aspect,
                    exceptions: e.exceptions,
                    channel: e.channel,
                    audience: e.audience,
                    polarity: e.polarity,
                    reason: "Imported style pack. Review wording and scope before confirming."
                        .into(),
                    review_id: None,
                    observation_ids: vec![],
                    supersedes: None,
                    valid_until: e.valid_until,
                },
            )?;
            proposed.push(row["preference_id"].clone());
        }
        tx.commit()?;
        Ok(json!({"proposed":proposed,"duplicates":duplicates}))
    }
}
