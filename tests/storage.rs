use rusqlite::Connection;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};
use tastequay::{Access, Store};
use tempfile::tempdir;
fn add(a: Value) -> Value {
    json!({"action":"add","project":"p","title":"sample","artifact_type":"poster","artifact":a})
}
#[test]
fn file_import_is_scoped_and_export_does_not_overwrite() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let root = d.path().join("inbox");
    fs::create_dir(&root).unwrap();
    fs::write(d.path().join("outside"), "private").unwrap();
    fs::write(root.join("data.txt"), "safe").unwrap();
    let cap = Access {
        import_root: Some(root.canonicalize().unwrap()),
        ..Default::default()
    };
    let input = add(json!({"path":"data.txt"}));
    assert!(s
        .call("reference_manage", input.clone(), &Access::default())
        .is_err());
    for v in [
        json!({"path":"../outside"}),
        json!({"path":"data.txt:hidden"}),
        json!({"path":d.path().join("outside")}),
        json!({"base64":"bad!"}),
        json!({"text":"x","asset_id":"foo"}),
        json!({"text":" "}),
        json!({"text":"a".repeat(65537)}),
        json!({"asset_id":"missing"}),
    ] {
        assert!(s.call("reference_manage", add(v), &cap).is_err())
    }
    let r = s.call("reference_manage", input, &cap).unwrap();
    let dest = d.path().join("export.txt");
    s.export(r["asset_id"].as_str().unwrap(), &dest).unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), "safe");
    assert!(s.export(r["asset_id"].as_str().unwrap(), &dest).is_err());
    assert_eq!(s.stats().unwrap()["assets"], 1);
}
#[test]
fn malformed_or_huge_images_fail_before_persisting() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let cap = Access {
        import_root: Some(d.path().canonicalize().unwrap()),
        ..Default::default()
    };
    fs::write(d.path().join("bad.png"), b"\x89PNG\r\n\x1a\nabc").unwrap();
    image::RgbImage::new(8193, 1)
        .save(d.path().join("wide.png"))
        .unwrap();
    let big = fs::File::create_new(d.path().join("too-large")).unwrap();
    big.set_len(25 * 1024 * 1024).unwrap();
    for file in ["bad.png", "wide.png", "too-large"] {
        assert!(s
            .call("reference_manage", add(json!({"path":file})), &cap)
            .is_err());
    }
    assert_eq!(s.stats().unwrap()["assets"], 0);
}
#[test]
fn checksums_detect_changed_payloads() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    s.call(
        "reference_manage",
        add(json!({"text":"red"})),
        &Access::default(),
    )
    .unwrap();
    s.doctor(true).unwrap();
    let db = Connection::open(d.path().join("tastequay.sqlite3")).unwrap();
    db.execute("UPDATE assets SET body=?", [&b"bad"[..]])
        .unwrap();
    assert!(s.doctor(true).is_err());
}
#[test]
fn never_adopt_other_databases() {
    let d = tempdir().unwrap();
    let db = Connection::open(d.path().join("tastequay.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE other(id TEXT);").unwrap();
    assert!(Store::open(d.path()).is_err());
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}
#[test]
fn decoded_demo_and_blind_sheet_are_reproducible() {
    let d = tempdir().unwrap();
    let s = Store::open(d.path()).unwrap();
    let access = Access::default();
    let r = tastequay::demo::seed(&s, &access).unwrap();
    assert!(tastequay::demo::seed(&s, &access).is_err());
    let a = d.path().join("a.jpg");
    let b = d.path().join("b.jpg");
    for path in [&a, &b] {
        s.export(r["review_id"].as_str().unwrap(), path).unwrap();
    }
    assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
    assert_eq!(image::image_dimensions(a).unwrap(), (1620, 768));
    let session = s
        .call(
            "session_manage",
            json!({"action":"get","session_id":r["session_id"]}),
            &access,
        )
        .unwrap();
    let original = d.path().join("original.png");
    s.export(
        session["candidates"][0]["asset_id"].as_str().unwrap(),
        &original,
    )
    .unwrap();
    assert_eq!(
        fs::read(original).unwrap(),
        include_bytes!("../examples/poster-0.png")
    );
    assert_eq!(s.doctor(true).unwrap()["hashes_checked"], 3);
}
fn package(dir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tastequay"))
        .arg("--home")
        .arg(dir)
        .arg("package")
        .output()
        .unwrap()
}
#[test]
fn installer_is_offline_idempotent_and_does_not_replace_unmanaged_paths() {
    let d = tempdir().unwrap();
    let home = d.path().join("sample space 空格");
    let first = package(&home);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(first.stdout, package(&home).stdout);
    let p: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert!(Path::new(p["executable"].as_str().unwrap()).is_file());
    let repo = home.join("agent-plugin");
    let file = repo.join("plugins/tastequay/.mcp.json");
    let cfg: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(cfg["mcpServers"]["tastequay"]["command"], p["executable"]);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugins/tastequay");
    let packaged = repo.join("plugins/tastequay");
    for name in [
        "skills/tastequay/SKILL.md",
        "skills/tastequay/references/workflow.md",
        "skills/tastequay/agents/openai.yaml",
        ".codex-plugin/plugin.json",
        ".claude-plugin/plugin.json",
    ] {
        let data = fs::read(packaged.join(name)).unwrap();
        assert_eq!(data, fs::read(source.join(name)).unwrap(), "{name}");
        if name.ends_with("plugin.json") {
            let manifest: Value = serde_json::from_slice(&data).unwrap();
            assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
        }
    }
    fs::write(repo.join(".tastequay-managed"), "other").unwrap();
    assert!(!package(&home).status.success());
}
