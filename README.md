<img src="plugins/tastequay/.claude-plugin/icon.png" align="right" width="76" height="76" alt="TasteQuay">

# TasteQuay · A taste layer for AI agents

**English** · [简体中文](README.zh-CN.md) · [大模型品味层使用指南](https://kirie123.github.io/TasteQuay/) · [Quickstart](docs/quickstart.md) · [Install](#install) · [MCP tools](#mcp-tools)

**Compare drafts in chat. Remember why you chose one.**

TasteQuay is a local-first MCP server and Agent Skill for **Codex** and **Claude Code**. Compare real drafts, explain what worked, and reuse your approved design and writing preferences across sessions. Start a review in one agent and continue in the other.

![TasteQuay compares three workshop posters side by side. A shows envelopes against an orange circle, B flags two missing fields on a quote request, and C turns three messages into one brief.](docs/comparison-en.jpg)

*Exported by TasteQuay* · [A — Inbox](examples/en/inbox.jpg) · [B — Quote request](examples/en/quote-request.jpg) · [C — Summary](examples/en/summary.jpg)

## One review, two kinds of feedback

> Keep B’s quote form, but use A’s orange and cream palette. For future workshop posters, open with a question our customers ask. That helps them recognize the problem at a glance.

**This revision** combines elements from A and B. Each letter stays attached to the draft you saw, even if you switch agents.

**Future posters** can open with a customer question once you confirm that preference. The orange palette stays with this draft. You can scope a preference to a project, audience, channel or type of work.

## How does a taste layer work?

A taste layer gives an LLM access to the reasons behind your creative decisions. For example, a writing preference might be “Open workshop invitations with a question the reader has asked.” A design preference might be “Show the missing fields on the form.” You decide which observations carry over.

TasteQuay stores the drafts, feedback and confirmed preferences in a local library. The agent retrieves relevant examples for the current brief. No model fine-tuning is required.

## A revision is useful evidence

“It feels too loud” might mean the colors, the headline or the layout. With feedback capture enabled for this project, your agent can keep those exact words, store its guess separately and link the next revision. When the same issue appears in another draft, inspect both examples before deciding whether to keep a rule.

Capture is **off by default**. Run `tastequay capture workshop feedback` for text only, or choose `artifacts` to allow the agent to attach drafts. `tastequay capture workshop off` stops future recording. The server receives explicit tool calls and does not watch your conversations. [Feedback, evidence and sharing](docs/feedback.md)

## Install

Choose **one** installer for the native `tastequay` command. Codex and Claude Code support a plugin with a Skill. For Pi, WorkBuddy, DeepSeek Harness or another stdio host, follow the [direct MCP setup](docs/clients/README.md#connect-without-a-plugin).

| Source | Command | Requirements |
| --- | --- | --- |
| [PyPI](https://pypi.org/project/tastequay/) | `python -m pip install tastequay` | Python 3.9+ on a supported platform |
| [crates.io](https://crates.io/crates/tastequay) | `cargo install tastequay --locked` | Rust 1.91+ and a C toolchain |

PyPI includes the compiled CLI for Windows x64, macOS on Intel and Apple silicon, and Linux x64 and ARM64 with glibc 2.28+. No Rust compiler is needed for these wheels. There is no Python import API.

**Upgrading from 0.1?** Back up the library with `tastequay backup before-upgrade.sqlite3` before starting the new server. Close old sessions and update all hosts sharing the library. Version 0.2 upgrades the schema on first open. Older clients cannot use the upgraded database.

For a plugin, use your host’s plugin-enabled CLI. Run the command for each host you use under the same account and with the same data directory.

| Host | After installing with pip or Cargo | If you already have the Windows executable |
| --- | --- | --- |
| Codex | `tastequay install codex` | `.\tastequay.exe install codex` |
| Claude Code | `tastequay install claude` | `.\tastequay.exe install claude` |

**Using uvx?** Skip the two steps above. Run `uvx tastequay@latest install codex` or `uvx tastequay@latest install claude`.

**Updating?** Run `python -m pip install --upgrade tastequay` or repeat the Cargo command, then rerun the plugin installer. Each plugin uses a private copy. With uvx, repeat the `@latest` command. [Refresh the Claude Code cache and verify the running version](docs/clients/README.md).

Open a **new session**. The installer registers `tastequay@tastequay-local` with the host. The executable bundles a Skill, a local stdio MCP server and SQLite storage. Your host provides the model and creative tools. TasteQuay needs no API key of its own.

## Try it in chat

For a finished piece, ask for exactly what you need. The Skill uses read-only lookup by default. Asking for three interview questions produces three questions in one answer.

> Use TasteQuay to write three interview questions for the workshop podcast. Follow the preferences I approved for project workshop.

For a comparison, ask to choose between drafts. You can try a writing review without an image model.

> Use TasteQuay to give me three different subject lines for a workshop on incomplete quote requests. Save them under project workshop. Show me A, B and C, then wait.

Here is one possible set of subject lines and a revision request.

| Draft | Subject line |
| :---: | --- |
| **A** | Bring a sample quote request to Friday’s workshop |
| **B** | Can you quote a job without a delivery date? |
| **C** | Before you quote, check the model, quantity and delivery date |

> Keep B’s question and turn C’s checklist into the opening sentence.

After giving feedback, open a new session in either host using the same local library.

> Use TasteQuay to resume the last workshop review. Show me what I wanted to keep and which preferences I confirmed.

You can also save a reference, mark a region of an image, or point to specific lines of text. The [quickstart](docs/quickstart.md) walks through a full review and shows how to connect another MCP client.

## MCP tools

The default interface uses **progressive disclosure**. An agent can read a small summary before deciding whether to open a reason, an exception, a previous decision or an image.

| Tool | Default behavior |
| --- | --- |
| `taste_recall` | Returns up to four relevant rule and reference summaries within 1,536 UTF-8 bytes |
| `taste_open` | Opens a single ID. Request a field, a page of text or an explicit image preview |
| `taste_action` | Pass `op` alone to see how one operation works. Add `args` to run it |

In compact mode each JSON text result is capped at 2,048 UTF-8 bytes. Agents can pass the last `etag` as `if_unchanged` to skip repeat results. Images, tool definitions and the rest of the conversation are outside this byte budget.

## Export a sample comparison

This PowerShell example exports the [built-in Chinese poster set](docs/comparison.jpg) into a new temporary library. Your main library stays untouched. If you have a standalone executable, replace `tastequay` with `.\tastequay.exe`.

```powershell
$demo = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$review = tastequay --home $demo demo | ConvertFrom-Json
tastequay --home $demo export $review.review_id (Join-Path $demo 'comparison.jpg')
```

## Storage and privacy

- The library stores original assets, reviews and preferences in SQLite. Use `tastequay backup` with a new filename to take a snapshot. The database and backups are unencrypted.
- Project names filter results within one library. Use separate libraries and OS permissions for confidential clients. Content sent back to your agent follows the host’s data handling settings.
- Text and images support direct review. Audio and video can be stored and annotated by timestamp. Playback and transcoding require other tools.

[English guide](docs/quickstart.md) · [MIT license](LICENSE)

Technical notes in Chinese · [Architecture](docs/architecture.md) · [MCP reference](docs/protocol.md) · [Operations](docs/operations.md) · [Test results](docs/verification.md)
