mod install;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use tastequay::{backup, catalog, restore, Access, Error, Result, Store};

const HELP: &str = r#"TasteQuay   |   local creative review for people and agents

tastequay [options] <command>
  capture PROJECT [off|feedback|artifacts]    local owner setting (default off)
  style export PROJECT NEW_FILE    active rules only, review before sharing
  style import PROJECT FILE        proposed rules only, no auto-approval
  export <id> <new-file>     original asset or JPEG comparison sheet for a review
  install <codex|claude>     register bundled Skill and MCP via the host CLI
  uninstall <codex|claude>   remove plugin registration, keep data
  package                    prepare a local marketplace without registering
  mcp [--full-tools]         compact stdio MCP, or direct operation tools
  tools [--compact]          JSON tool schemas
  call [--compact] <tool> <JSON|@file|->   use - to read UTF-8 JSON from stdin
  demo                       seed original comparison in an empty library
  stats                      library counts and unique asset bytes
  doctor [--deep]            SQLite integrity, links and optional asset checksums
  backup <new-file>          online snapshot, never overwrites
  restore <file>             verify and restore to an unused home
  gc [--apply]               estimate, or delete unreferenced blobs

Options before command:
  --home DIR                 dedicated local library (TASTEQUAY_HOME)
  --import-root DIR          allow relative file imports for local call or MCP
  --owner                    enable human decisions for call/tools only
  --allow-delete             allow agent deletion for call or MCP only
  --version                  print version
"#;
fn bad(msg: &str) -> Error {
    Error::Invalid(msg.into())
}
fn home() -> Result<PathBuf> {
    if let Some(path) = env::var_os("TASTEQUAY_HOME") {
        return Ok(path.into());
    }
    if cfg!(windows) {
        return Ok(PathBuf::from(
            env::var_os("LOCALAPPDATA").ok_or_else(|| bad("Specify --home"))?,
        )
        .join("TasteQuay"));
    }
    if let Some(base) = env::var_os("XDG_DATA_HOME") {
        return Ok(PathBuf::from(base).join("tastequay"));
    }
    Ok(
        PathBuf::from(env::var_os("HOME").ok_or_else(|| bad("Specify --home"))?)
            .join(".local/share/tastequay"),
    )
}
fn read_arg(arg: &str) -> Result<Value> {
    let mut buf = vec![];
    let max = 36 * 1024 * 1024;
    if arg == "-" {
        io::stdin().take(max + 1).read_to_end(&mut buf)?;
    } else if let Some(file) = arg.strip_prefix('@') {
        fs::File::open(file)?.take(max + 1).read_to_end(&mut buf)?;
    } else {
        buf.extend_from_slice(arg.as_bytes())
    }
    if buf.len() > max as usize {
        return Err(bad("JSON input exceeds 36 MiB"));
    }
    Ok(serde_json::from_slice(
        buf.strip_prefix(&[239, 187, 191]).unwrap_or(&buf),
    )?)
}
fn execute() -> Result<Option<Value>> {
    let mut args = env::args().skip(1).peekable();
    let mut root = None;
    let mut access = Access::default();
    let cmd = loop {
        match args.next().as_deref() {
            Some("--home") => {
                root = Some(PathBuf::from(
                    args.next().ok_or_else(|| bad("Missing home path"))?,
                ))
            }
            Some("--import-root") => {
                let path = PathBuf::from(args.next().ok_or_else(|| bad("Missing import path"))?)
                    .canonicalize()?;
                if !path.is_dir() {
                    return Err(bad("Import root must be a directory"));
                }
                access.import_root = Some(path);
            }
            Some("--owner") => access.owner = true,
            Some("--allow-delete") => access.allow_delete = true,
            Some("--version" | "-V") => {
                println!("tastequay {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            Some("help" | "--help" | "-h") | None => {
                print!("{HELP}");
                return Ok(None);
            }
            Some(cmd) => break cmd.to_string(),
        }
    };
    if access.owner && !matches!(cmd.as_str(), "call" | "tools") {
        return Err(bad("--owner is only valid with call or tools"));
    }
    if (access.import_root.is_some() || access.allow_delete)
        && !matches!(cmd.as_str(), "call" | "mcp")
    {
        return Err(bad("Use file/delete capabilities with call or mcp only"));
    }
    let rest: Vec<String> = args.collect();
    let tail: Vec<&str> = rest.iter().map(String::as_str).collect();
    let root = match root {
        Some(r) => r,
        None => home()?,
    };
    if root.as_os_str().is_empty() {
        return Err(bad("Empty home directory"));
    }
    let open = || Store::open(&root);
    let v = match (cmd.as_str(), tail.as_slice()) {
        ("install", [host]) => install::register(&root, host, true)?,
        ("uninstall", [host]) => install::register(&root, host, false)?,
        ("package", []) => install::package(&root)?,
        ("tools", []) => catalog(access.owner),
        ("tools", ["--compact"]) => tastequay::compact::catalog(),
        ("backup", [dest]) => backup(&root, Path::new(dest))?,
        ("restore", [source]) => restore(&root, Path::new(source))?,
        ("style", ["export", project, dest]) => open()?.export_style(project, Path::new(dest))?,
        ("style", ["import", project, source]) => {
            open()?.import_style(project, Path::new(source))?
        }
        ("capture", [project]) => open()?.call("capture", json!({"project":project}), &access)?,
        ("capture", [project, mode]) => open()?.call(
            "capture",
            json!({"project":project,"mode":mode}),
            &Access {
                owner: true,
                ..Access::default()
            },
        )?,
        ("stats", []) => open()?.stats()?,
        ("doctor", [] | ["--deep"]) => open()?.doctor(!tail.is_empty())?,
        ("gc", [] | ["--apply"]) => open()?.gc(!tail.is_empty())?,
        ("demo", []) => tastequay::demo::seed(&open()?, &access)?,
        ("call", ["--compact", name, arg]) => {
            open()?.call_compact(name, read_arg(arg)?, &access)?
        }
        ("call", [name, arg]) => open()?.call(name, read_arg(arg)?, &access)?,
        ("call", [name]) => open()?.call(name, json!({}), &access)?,
        ("export", [id, file]) => open()?.export(id, Path::new(file))?,
        ("mcp", [] | ["--full-tools"]) => {
            tastequay::mcp::serve(open()?, access, !tail.is_empty())?;
            return Ok(None);
        }
        _ => {
            return Err(bad(
                "Unknown command or invalid arguments. See tastequay --help.",
            ))
        }
    };
    Ok(Some(v))
}
fn main() {
    match execute() {
        Ok(Some(v)) => println!("{v}"),
        Ok(None) => (),
        Err(e) => {
            eprintln!("{}", e.json());
            std::process::exit(1)
        }
    }
}
