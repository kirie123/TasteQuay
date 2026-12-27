<img src="plugins/tastequay/.claude-plugin/icon.png" align="right" width="76" height="76" alt="TasteQuay">

# TasteQuay

**English** · [简体中文](README.zh-CN.md) · [Quickstart](docs/quickstart.md) · [Install](#install) · [MCP tools](#mcp-tools)

**Compare drafts in chat. Remember why you chose one.**

TasteQuay is a local-first MCP server and Agent Skill for **Codex** and **Claude Code**. It keeps the drafts you reviewed, the parts you picked, and the design and writing preferences you approve. Start a review in one agent and continue it in the other using the same local library.

## One review, two kinds of feedback

Ask your agent to write three subject lines for a workshop about quoting jobs.

| Draft | Subject line |
| :---: | --- |
| **A** | Bring a real quote request to Friday’s workshop |
| **B** | Can you quote a job without a delivery date? |
| **C** | Before you quote, check the model, quantity and delivery date |

> Keep B’s question and turn C’s checklist into the opening sentence. For future workshop emails, start with a problem the reader recognizes. That helps people decide whether to attend.

**This revision** uses the question from B and the checklist from C. Each letter stays attached to the draft you saw, even if you switch agents.

**Future emails** can reuse the problem-first opening once you confirm that preference. You can scope it to a project, audience, channel or type of work. Picking B alone never creates a rule.

<details>
<summary><strong>See a real A/B/C poster comparison</strong></summary>

![TasteQuay poster review. A shows an overflowing inbox, B highlights missing fields in a quote request, and C summarizes three messages on one page.](docs/comparison.jpg)

This sheet was exported from the [three bundled posters](examples) with Chinese copy. Blind review shuffles the order once per round. You can select one design, combine parts, or reject the entire round.

</details>

## Install

Use a plugin-capable `codex` or `claude` CLI. Building from GitHub requires Rust 1.91 or newer and a C toolchain.

```sh
cargo install --git https://github.com/kirie123/TasteQuay --locked
```

Choose your host, or run both commands under the same account to share a library.

| Host | After installing with Cargo | If you already have the Windows executable |
| --- | --- | --- |
| Codex | `tastequay install codex` | `.\tastequay.exe install codex` |
| Claude Code | `tastequay install claude` | `.\tastequay.exe install claude` |

Open a **new session**. The installer registers `tastequay@tastequay-local` with the host. The executable bundles a Skill, a local stdio MCP server and SQLite storage. Your host provides the model and creative tools. TasteQuay needs no API key of its own.

## Try it in chat

> Use TasteQuay to give me three different subject lines for a workshop on incomplete quote requests. Save them under project workshop. Show me A, B and C, then wait.

After you give feedback, open a new session in either host.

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

This PowerShell example uses the built-in posters and a new temporary library. It leaves your main library untouched. If you have a standalone executable, replace `tastequay` with `.\tastequay.exe`.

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
