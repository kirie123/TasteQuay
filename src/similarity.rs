//! Optional local cosine search. The caller supplies its own text/image embeddings.
//! Raw vectors never go into tool results, summaries or shared style packs.
use crate::{check, invalid, key, knowledge, Result};
use rusqlite::{params, Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Embedding {
    /// Include the encoder revision in the space name.
    model: String,
    values: Vec<f32>,
}
fn normalize(e: Embedding) -> Result<(String, Vec<f32>)> {
    key(&e.model, "model", true)?;
    check(
        (2..=4096).contains(&e.values.len()),
        "Embedding dimensions must be 2..4096",
    )?;
    let norm = e
        .values
        .iter()
        .map(|x| f64::from(*x).powi(2))
        .sum::<f64>()
        .sqrt();
    check(
        norm.is_finite() && norm > 0.0,
        "Expected a nonzero finite embedding",
    )?;
    Ok((
        e.model,
        e.values
            .into_iter()
            .map(|v| (f64::from(v) / norm) as f32)
            .collect(),
    ))
}
pub fn insert(c: &Connection, rid: &str, e: Embedding) -> Result<()> {
    let (model, v) = normalize(e)?;
    let bytes = v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
    c.execute(
        "INSERT INTO embeddings(ref_id,model,dims,vector) VALUES(?,?,?,?)",
        params![rid, model, v.len(), bytes],
    )?;
    Ok(())
}
fn unpack(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}
pub fn similar(
    c: &Connection,
    project: &str,
    kind: &str,
    rid: Option<String>,
    embedding: Option<Embedding>,
    (n, o): (u32, u32),
) -> Result<Value> {
    key(project, "project", false)?;
    key(kind, "artifact_type", true)?;
    check(
        o < 200,
        "Similarity search is limited to the top 200 matches",
    )?;
    let family = knowledge::family(kind);
    let (model, query) = match (&rid, embedding) {
        (None, Some(e)) => normalize(e)?,
        (Some(id), None) => {
            let (model, bytes): (String, Vec<u8>) = c
                .query_row(
                    "SELECT e.model,e.vector FROM embeddings e JOIN refs r ON e.ref_id=r.id
                WHERE r.id=? AND r.project IN ('',?) AND r.kind IN ('*',?,?)",
                    params![id, project, kind, family],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| invalid("No embedded reference in this scope"))?;
            (model, unpack(&bytes).collect())
        }
        _ => return Err(invalid("Supply one reference_id or embedding")),
    };
    let mut stmt = c.prepare(
        "SELECT e.ref_id,e.vector FROM embeddings e JOIN refs r ON r.id=e.ref_id
        WHERE e.model=? AND e.dims=? AND r.project IN ('',?) AND r.kind IN ('*',?,?) AND r.id!=?",
    )?;
    let mut rows = stmt.query(params![
        model,
        query.len(),
        project,
        kind,
        family,
        rid.as_deref().unwrap_or("")
    ])?;
    let cap = (o + n).min(200) as usize;
    let mut best: Vec<(f64, String)> = Vec::with_capacity(cap + 1);
    while let Some(row) = rows.next()? {
        let bytes = row
            .get_ref(1)?
            .as_blob()
            .map_err(|_| invalid("Invalid vector"))?;
        let score = query
            .iter()
            .zip(unpack(bytes))
            .map(|(a, b)| f64::from(*a) * f64::from(b))
            .sum::<f64>()
            .clamp(-1., 1.);
        check(score.is_finite(), "Invalid vector")?;
        let id = row
            .get_ref(0)?
            .as_str()
            .map_err(|_| invalid("Invalid reference ID"))?;
        let pos = best.partition_point(|(s, k)| *s > score || (*s == score && k.as_str() < id));
        if pos <= cap {
            if best.len() > cap {
                best.pop();
            }
            best.insert(pos, (score, id.to_owned()));
        }
    }
    let mut items = vec![];
    for (score, id) in best.iter().skip(o as usize).take(cap - o as usize) {
        let mut item = knowledge::ref_header(c, id)?;
        item["score"] = json!(score);
        items.push(item);
    }
    Ok(
        json!({"items":items,"more":best.len()>cap && cap<200,"truncated":best.len()>cap && cap==200}),
    )
}
