use crate::{check, conflict, invalid, one, Result};
use rusqlite::{backup::Backup, Connection, OpenFlags, TransactionBehavior};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const APP: i64 = 0x54515559;
const VERSION: i64 = 2;
const DB: &str = "tastequay.sqlite3";
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}
fn connect(path: &Path, create: bool) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let c = Connection::open_with_flags(path, flags)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA cache_size=-4096;
        PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=1000; PRAGMA journal_size_limit=16777216;")?;
    Ok(c)
}
fn identity(c: &Connection) -> Result<(i64, i64)> {
    Ok((
        c.query_row("PRAGMA application_id", [], |r| r.get(0))?,
        c.query_row("PRAGMA user_version", [], |r| r.get(0))?,
    ))
}
fn verify(c: &Connection) -> Result<()> {
    check(
        matches!(identity(c)?, (APP, 1 | VERSION)),
        "Incompatible library or schema",
    )?;
    check(
        c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
        "Integrity check failed",
    )?;
    check(
        !c.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "Invalid foreign keys",
    )
}
impl Store {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        fs::create_dir_all(&root)?;
        let path = root.as_ref().join(DB);
        let mut c = connect(&path, true)?;
        if identity(&c)? != (APP, VERSION) {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            match identity(&tx)? {
                (0, 0) if !tx.prepare("SELECT 1 FROM sqlite_master")?.exists([])? => {
                    tx.execute_batch(include_str!("schema.sql"))?;
                    tx.execute_batch(include_str!("upgrade_v2.sql"))?
                }
                (APP, 1) => tx.execute_batch(include_str!("upgrade_v2.sql"))?,
                (APP, VERSION) => (),
                _ => return Err(invalid("Unknown database or schema version")),
            }
            tx.commit()?;
        }
        let mode: String = c.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        check(
            mode.eq_ignore_ascii_case("wal"),
            "WAL is required. Choose a local disk.",
        )?;
        Ok(Self { path })
    }
    pub(crate) fn connection(&self) -> Result<Connection> {
        connect(&self.path, false)
    }
    pub fn stats(&self) -> Result<Value> {
        let c = self.connection()?;
        one(&c,"SELECT json_object('schema',?1,'assets',count(*),'asset_bytes',coalesce(sum(bytes),0),
            'sessions',(SELECT count(*) FROM sessions),'candidates',(SELECT count(*) FROM candidates),
            'pending',(SELECT count(*) FROM reviews WHERE decided IS NULL),
            'references',(SELECT count(*) FROM refs),'confirmed',(SELECT count(*) FROM active_rules),
            'observations',(SELECT count(*) FROM observations),'embeddings',(SELECT count(*) FROM embeddings),
            'retired',(SELECT count(*) FROM preferences WHERE retired_by IS NOT NULL),
            'expired',(SELECT count(*) FROM preferences WHERE state='confirmed' AND retired_by IS NULL AND valid_until<date('now')),
            'proposed',(SELECT count(*) FROM preferences WHERE state='proposed')) FROM assets",[VERSION],"library")
    }
    pub fn doctor(&self, deep: bool) -> Result<Value> {
        let mut c = self.connection()?;
        let tx = c.transaction()?;
        verify(&tx)?;
        check(!tx.prepare("SELECT 1 FROM refs r LEFT JOIN ref_search s ON r.rowid=s.rowid WHERE s.rowid IS NULL LIMIT 1")?.exists([])?,"Missing search entries")?;
        check(
            !tx.prepare(
                "SELECT 1 FROM preferences p LEFT JOIN pref_search f ON p.seq=f.rowid
            WHERE (p.state='confirmed') != (f.rowid IS NOT NULL) LIMIT 1",
            )?
            .exists([])?,
            "Preference search mismatch",
        )?;
        check(
            !tx.prepare(
                "SELECT 1 FROM reviews r WHERE json_type(ordered_ids)!='array'
            OR json_array_length(ordered_ids) NOT BETWEEN 1 AND 12
            OR (SELECT count(DISTINCT k.id) FROM json_each(r.ordered_ids) e
             JOIN candidates k ON k.id=e.value AND k.session_id=r.session_id AND k.round=r.round)
                !=json_array_length(r.ordered_ids) LIMIT 1",
            )?
            .exists([])?,
            "Broken review membership",
        )?;
        check(!tx.prepare("SELECT 1 FROM sessions s WHERE (state='pending') != EXISTS
            (SELECT 1 FROM reviews r WHERE r.session_id=s.id AND r.decided IS NULL) OR
            (state='finalized' AND NOT EXISTS (SELECT 1 FROM candidates k WHERE k.session_id=s.id AND k.id=s.winner)) LIMIT 1")?.exists([])?,"Broken review state")?;
        check(!tx.prepare("SELECT 1 FROM observations child JOIN observations parent ON child.parent_id=parent.id
            WHERE parent.seq>=child.seq OR parent.project!=child.project OR parent.kind!=child.kind
            OR parent.audience!=child.audience OR parent.channel!=child.channel OR parent.change_note IS NULL LIMIT 1")?.exists([])?, "Invalid observation lineage")?;
        check(!tx.prepare("SELECT 1 FROM evidence e JOIN preferences p ON p.id=e.preference_id
            JOIN observations o ON e.observation_id=o.id WHERE p.project!=o.project OR p.kind!=o.kind
            OR p.aspect!=o.aspect OR p.audience!=o.audience OR p.channel!=o.channel LIMIT 1")?.exists([])?, "Invalid evidence scope")?;
        let mut verified = 0;
        if deep {
            let mut query = tx.prepare("SELECT id,body FROM assets")?;
            let mut cursor = query.query([])?;
            while let Some(row) = cursor.next()? {
                let hash = row.get::<_, String>(0)?;
                let bytes = row
                    .get_ref(1)?
                    .as_blob()
                    .map_err(|_| invalid("Bad asset"))?;
                check(
                    crate::assets::digest(bytes) == hash,
                    "Asset checksum mismatch",
                )?;
                verified += 1;
            }
        }
        tx.commit()?;
        Ok(json!({"integrity":"ok","hashes_checked":verified,"stats":self.stats()?}))
    }
    pub fn gc(&self, apply: bool) -> Result<Value> {
        let mut c = self.connection()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let unused = " FROM assets a WHERE NOT EXISTS(SELECT 1 FROM candidates WHERE asset_id=a.id)
                 AND NOT EXISTS(SELECT 1 FROM refs WHERE asset_id=a.id)
                 AND NOT EXISTS(SELECT 1 FROM observations WHERE original=a.id)
                 AND NOT EXISTS(SELECT 1 FROM observations WHERE revised=a.id)";
        let mut stats = one(
            &tx,
            &format!(
                "SELECT json_object('unused',count(*),'bytes',coalesce(sum(bytes),0)){unused}"
            ),
            [],
            "stats",
        )?;
        if apply {
            tx.execute(
                &format!("DELETE FROM assets WHERE id IN(SELECT a.id{unused})"),
                [],
            )?;
        }
        tx.commit()?;
        stats["applied"] = json!(apply);
        Ok(stats)
    }
}
// Reserve the destination and use SQLite's online backup API. Never overwrite a library.
fn snapshot(source: &Path, dest: &Path) -> Result<Value> {
    let src = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    check(
        matches!(identity(&src)?, (APP, 1 | VERSION)),
        "Invalid backup source",
    )?;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut path = dest.as_os_str().to_owned();
        path.push(suffix);
        if Path::new(&path).try_exists()? {
            return Err(conflict("Destination or SQLite sidecar already exists"));
        }
    }
    // Pin a stable snapshot even under continuous writes; do not restart a moving backup.
    src.execute_batch("PRAGMA trusted_schema=OFF; BEGIN DEFERRED;")?;
    let dir = dest.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.tmp", crate::id("snapshot")));
    fs::File::create_new(&tmp)?;
    let op = (|| -> Result<()> {
        let mut out = connect(&tmp, false)?;
        {
            let b = Backup::new(&src, &mut out)?;
            let start = std::time::Instant::now();
            loop {
                match b.step(256)? {
                    rusqlite::backup::StepResult::Done => break,
                    rusqlite::backup::StepResult::More => (),
                    _ if start.elapsed() > Duration::from_secs(30) => {
                        return Err(conflict("Backup source or destination busy"))
                    }
                    _ => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
        out.execute_batch("PRAGMA journal_mode=DELETE;")?;
        verify(&out)?;
        drop(out);
        fs::hard_link(&tmp, dest)?;
        Ok(())
    })();
    let _ = fs::remove_file(&tmp);
    op?;
    Ok(json!({"verified":true,"bytes":fs::metadata(dest)?.len(),"path":dest}))
}
pub fn backup(root: &Path, dest: &Path) -> Result<Value> {
    snapshot(&root.join(DB), dest)
}
pub fn restore(root: &Path, source: &Path) -> Result<Value> {
    snapshot(source, &root.join(DB))
}
