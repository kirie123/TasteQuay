//! One local library per trust boundary. All transports use the same command handlers.
mod assets;
pub mod compact;
mod db;
pub mod demo;
mod feedback;
mod knowledge;
pub mod mcp;
mod sessions;
mod sharing;
mod sheet;
mod similarity;
mod tools;
use chrono::{SecondsFormat, Utc};
pub use db::{backup, restore, Store};
use rand::{rngs::OsRng, RngCore};
use rusqlite::{Connection, OptionalExtension, Params};
use serde_json::{json, Value};
pub use tools::{catalog, Access};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0} not found")]
    Missing(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Db(#[from] rusqlite::Error),
    #[error("Invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) | Self::Json(_) => "invalid_input",
            Self::Conflict(_) => "conflict",
            Self::Forbidden(_) => "forbidden",
            Self::Missing(_) => "not_found",
            Self::Io(_) => "io_error",
            Self::Db(e) => match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                    "busy"
                }
                Some(rusqlite::ErrorCode::ConstraintViolation) => "conflict",
                _ => "storage_error",
            },
        }
    }
    pub fn json(&self) -> Value {
        let message = match self {
            Self::Db(_) if self.code() == "busy" => "Library busy. Retry shortly.".to_string(),
            Self::Db(_) if self.code() == "conflict" => {
                "Duplicate or referenced entry.".to_string()
            }
            Self::Db(_) => "Storage operation failed. Run doctor.".to_string(),
            _ => self.to_string(),
        };
        json!({"error":{"code":self.code(),"message":message}})
    }
}
fn invalid(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}
fn conflict(msg: impl Into<String>) -> Error {
    Error::Conflict(msg.into())
}
fn check(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(invalid(msg))
    }
}
fn field(s: &str, name: &str, max: usize, required: bool) -> Result<()> {
    if required && s.trim().is_empty() {
        return Err(invalid(format!("{name} is required")));
    }
    if s.contains('\0') || s.chars().count() > max {
        return Err(invalid(format!("Invalid {name} (max {max} characters)")));
    }
    Ok(())
}
fn key(s: &str, name: &str, required: bool) -> Result<()> {
    field(s, name, 96, required)?;
    check(
        s.trim() == s && !s.chars().any(char::is_control),
        "Keys cannot contain control characters or surrounding spaces",
    )
}
fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true)
}
fn id(prefix: &str) -> String {
    let mut buf = [0; 16];
    OsRng.fill_bytes(&mut buf);
    format!("{prefix}_{:032x}", u128::from_be_bytes(buf))
}
fn one(c: &Connection, sql: &str, args: impl Params, name: &str) -> Result<Value> {
    c.query_row(sql, args, |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Missing(name.to_owned()))
}
fn many(c: &Connection, sql: &str, args: impl Params) -> Result<Vec<Value>> {
    let mut statement = c.prepare(sql)?;
    let rows = statement.query_map(args, |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
fn page(limit: Option<u32>, offset: Option<u32>) -> Result<(u32, u32)> {
    let n = limit.unwrap_or(20);
    check((1..=50).contains(&n), "limit must be 1..50")?;
    Ok((n, offset.unwrap_or(0)))
}
