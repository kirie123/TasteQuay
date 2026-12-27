//! Prepare a local, self-contained marketplace. Native host CLIs own registration.
//! This module never edits host configuration files or starts a daemon.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
use tastequay::{Error, Result};

const MARKET: &str = "tastequay-local";
const SELECTOR: &str = "tastequay@tastequay-local";
const MARKER: &str = "TasteQuay managed marketplace v1\n";
const PACKAGE_FILES: &[(&str, &str)] = &[
    (
        "plugins/tastequay/skills/tastequay/references/workflow.md",
        include_str!("../plugins/tastequay/skills/tastequay/references/workflow.md"),
    ),
    ("plugins/tastequay/LICENSE", include_str!("../LICENSE")),
    (
        "plugins/tastequay/README.md",
        include_str!("../plugins/tastequay/README.md"),
    ),
    (
        ".agents/plugins/marketplace.json",
        include_str!("../.agents/plugins/marketplace.json"),
    ),
    (
        ".claude-plugin/marketplace.json",
        include_str!("../.claude-plugin/marketplace.json"),
    ),
    (
        "plugins/tastequay/.codex-plugin/plugin.json",
        include_str!("../plugins/tastequay/.codex-plugin/plugin.json"),
    ),
    (
        "plugins/tastequay/.claude-plugin/plugin.json",
        include_str!("../plugins/tastequay/.claude-plugin/plugin.json"),
    ),
    (
        "plugins/tastequay/skills/tastequay/SKILL.md",
        include_str!("../plugins/tastequay/skills/tastequay/SKILL.md"),
    ),
    (
        "plugins/tastequay/skills/tastequay/agents/openai.yaml",
        include_str!("../plugins/tastequay/skills/tastequay/agents/openai.yaml"),
    ),
];
fn message(s: impl Into<String>) -> Error {
    Error::Invalid(s.into())
}
fn sha(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = [0; 65536];
    loop {
        let len = file.read(&mut chunk)?;
        if len == 0 {
            break;
        }
        hasher.update(&chunk[..len]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
fn install_file(path: &Path, data: &[u8]) -> Result<()> {
    if fs::read(path).is_ok_and(|bytes| bytes == data) {
        return Ok(());
    }
    let parent = path
        .parent()
        .ok_or_else(|| message("Invalid install path"))?;
    fs::create_dir_all(parent)?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    f.persist(path).map_err(|e| e.error)?;
    Ok(())
}
fn local_root(root: &Path) -> Result<PathBuf> {
    let path = fs::canonicalize(root)?;
    #[cfg(windows)]
    if let Some(plain) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        if plain.starts_with("UNC\\") {
            return Err(message("Use a local disk"));
        }
        return Ok(PathBuf::from(plain));
    }
    Ok(path)
}
pub fn package(root: &Path) -> Result<Value> {
    fs::create_dir_all(root)?;
    let root = local_root(root)?;
    let repo = root.join("agent-plugin");
    let marker = repo.join(".tastequay-managed");
    if repo.exists()
        && (repo.is_symlink() || fs::read_to_string(&marker).ok().as_deref() != Some(MARKER))
    {
        return Err(Error::Conflict(
            "Refusing to replace an unmanaged directory".into(),
        ));
    }
    let source = env::current_exe()?;
    let digest = sha(&source)?;
    let bin = root.join("runtime").join(&digest[..16]);
    let path = bin.join(format!("tastequay{}", env::consts::EXE_SUFFIX));
    fs::create_dir_all(&bin)?;
    if !path.exists() {
        let f = tempfile::NamedTempFile::new_in(&bin)?;
        fs::copy(&source, f.path())?;
        f.persist_noclobber(&path).map_err(|e| e.error)?;
    }
    if path.is_symlink() || sha(&path)? != digest {
        return Err(message("Runtime integrity check failed"));
    }
    let inbox = root.join("inbox");
    fs::create_dir_all(&inbox)?;
    if inbox.is_symlink() {
        return Err(message("Use a real directory for the import inbox"));
    }
    install_file(&marker, MARKER.as_bytes())?;
    for (name, content) in PACKAGE_FILES {
        install_file(&repo.join(name), content.as_bytes())?;
    }
    install_file(
        &repo.join("plugins/tastequay/.claude-plugin/icon.png"),
        include_bytes!("../plugins/tastequay/.claude-plugin/icon.png"),
    )?;
    let mcp = json!({"mcpServers":{"tastequay":{"command":path,"args":["--home",root,"--import-root",inbox,"mcp"]}}});
    install_file(
        &repo.join("plugins/tastequay/.mcp.json"),
        &serde_json::to_vec_pretty(&mcp)?,
    )?;
    Ok(
        json!({"marketplace":repo,"executable":path,"home":root,"import_root":inbox,"sha256":digest}),
    )
}
fn run(host: &str, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new(host).args(args).output().map_err(|e| {
        message(format!(
            "Cannot start {host} on PATH ({e}). Use package for manual installation."
        ))
    })?;
    if !output.status.success() {
        let text = if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        };
        return Err(message(format!(
            "{host} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(text)
                .chars()
                .take(700)
                .collect::<String>()
        )));
    }
    Ok(output.stdout)
}
fn registration(host: &str) -> Result<Option<PathBuf>> {
    let bytes = run(host, &["plugin", "marketplace", "list", "--json"])?;
    let data: Value = serde_json::from_slice(&bytes)?;
    let rows = if host == "codex" {
        &data["marketplaces"]
    } else {
        &data
    };
    let list = rows
        .as_array()
        .ok_or_else(|| message("Unknown host marketplace format. Use package."))?;
    for row in list {
        if row["name"] == MARKET {
            let path = if host == "codex" {
                row["root"].as_str()
            } else {
                row["path"]
                    .as_str()
                    .or_else(|| row["installLocation"].as_str())
            };
            return path.map(|s| Some(PathBuf::from(s))).ok_or_else(|| {
                message("Conflicting marketplace. Inspect the host's plugin list first.")
            });
        }
    }
    Ok(None)
}
pub fn register(root: &Path, host: &str, install: bool) -> Result<Value> {
    if !matches!(host, "codex" | "claude") {
        return Err(message("Choose codex or claude"));
    }
    let existing = registration(host)?;
    if let Some(p) = &existing {
        let repo = root.join("agent-plugin");
        if !repo.is_dir()
            || local_root(p)? != local_root(&repo)?
            || fs::read_to_string(repo.join(".tastequay-managed"))? != MARKER
        {
            return Err(Error::Conflict(
                "Another source already uses tastequay-local. No changes made.".into(),
            ));
        }
    }
    if install {
        let mut out = package(root)?;
        if existing.is_none() {
            let source = out["marketplace"]
                .as_str()
                .ok_or_else(|| message("Invalid path"))?;
            run(host, &["plugin", "marketplace", "add", source])?;
        }
        run(
            host,
            &[
                "plugin",
                if host == "codex" { "add" } else { "install" },
                SELECTOR,
            ],
        )?;
        out["installed"] = json!(host);
        out["next"] = json!(
            "Start a new agent session and ask TasteQuay to recall preferences for your project."
        );
        Ok(out)
    } else {
        if existing.is_some() {
            run(
                host,
                &[
                    "plugin",
                    if host == "codex" {
                        "remove"
                    } else {
                        "uninstall"
                    },
                    SELECTOR,
                ],
            )?;
            run(host, &["plugin", "marketplace", "remove", MARKET])?;
        }
        Ok(json!({"unregistered":host,"data_retained":true}))
    }
}
