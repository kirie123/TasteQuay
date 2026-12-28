# TasteQuay for Codex and Claude Code

**Keep your design and writing preferences across sessions.** TasteQuay is a local-first MCP server and Agent Skill. Compare drafts in chat, keep specific parts of different versions, and tell your agent which decisions should carry over to the next brief.

[Project overview](../README.md) · [简体中文](../README.zh-CN.md) · [中文图解与示例](https://kirie123.github.io/TasteQuay/) · [Install](#install) · [Try a review](#try-a-review) · [MCP setup](#mcp-setup)

> Use the form from B with the colors from A. For future posters in this project, open with a question the customer actually asks.

![Three poster drafts compared in TasteQuay. A shows a stack of envelopes, B highlights missing fields on a quote request, and C turns three messages into a one-page summary.](comparison-en.jpg)

The first sentence revises this poster. The second proposes a project preference. You can approve that rule without making orange the default for every poster. TasteQuay exported this sheet from three English drafts. To try it yourself, save [A](../examples/en/inbox.jpg), [B](../examples/en/quote-request.jpg) and [C](../examples/en/summary.jpg) and ask your agent to compare them in that order.

## Install

Choose **one** installer for the native `tastequay` command. Codex and Claude Code support a plugin with a Skill. For Pi, WorkBuddy, DeepSeek Harness or another stdio host, follow the [direct MCP setup](clients/README.md#connect-without-a-plugin).

| Source | Command | Requirements |
| --- | --- | --- |
| [PyPI](https://pypi.org/project/tastequay/) | `python -m pip install tastequay` | Python 3.9+ on a supported platform |
| [crates.io](https://crates.io/crates/tastequay) | `cargo install tastequay --locked` | Rust 1.91+ and a C toolchain |

PyPI includes the compiled CLI for Windows x64, macOS on Intel and Apple silicon, and Linux x64 and ARM64 with glibc 2.28+. No Rust compiler is needed for these wheels. There is no Python import API.

**Upgrading from 0.1?** Back up the library with `tastequay backup before-upgrade.sqlite3` before starting the new server. Close old sessions and update all hosts sharing the library. Version 0.2 upgrades the schema on first open. Older clients cannot use the upgraded database.

For a plugin, use your host’s plugin-enabled CLI. Run the command for each host you use under the same account and with the same data directory.

| Host | Install the plugin | Remove the plugin and keep the library |
| --- | --- | --- |
| Codex | `tastequay install codex` | `tastequay uninstall codex` |
| Claude Code | `tastequay install claude` | `tastequay uninstall claude` |

**Using uvx?** Skip the two steps above. Run `uvx tastequay@latest install codex` or `uvx tastequay@latest install claude`.

**Updating?** Run `python -m pip install --upgrade tastequay` or repeat the Cargo command, then rerun the plugin installer. Each plugin uses a private copy. With uvx, repeat the `@latest` command. [Refresh the Claude Code cache and verify the running version](clients/README.md).

Open a **new session**. The plugin is named `tastequay@tastequay-local`. A single executable includes the Skill, local server and SQLite storage. Your agent supplies the writing or image tools. TasteQuay has no separate model account or API key.

## Try a review

The Skill treats ordinary work as read-only by default. [Project capture](feedback.md) lets you opt in to feedback from revisions. Ask for a comparison when you want a review. Start with text so you can test the whole process without an image model.

**1. Ask for alternatives.**

> Use TasteQuay to write three subject lines for a workshop on incomplete quote requests. Save them in project workshop. Try a question, a concrete example, and a direct invitation. Show me the actual drafts as A, B and C, then wait.

**2. Pick parts to combine.**

> Keep B's opening and C's invitation. Give me two shorter versions.

Letters refer to the order you saw. A blind review shuffles the candidates once and keeps the labels fixed for that round. Mixing parts opens a new round. You can still inspect the original drafts.

**3. Decide what to remember.**

> The second version is final. For workshop emails, lead with a concrete problem because our readers need to recognize it immediately. Remember this for workshop only.

Choosing a winner records a decision. Only an approved preference affects future recall. If the client supports MCP form elicitation, check the proposed rule and scope in the confirmation prompt. Otherwise it stays pending for the library owner to review.

**4. Resume in the other agent.**

> Use TasteQuay to open the last review in workshop. What did I keep, and which preference did I approve? Show me the result before writing anything new.

Both clients need access to the same local library. They share saved drafts, feedback and authorized preferences. Your chat history stays with its original host.

## MCP setup

The installer registers the server for you. For another client that supports the Model Context Protocol, add the following configuration only if `tastequay` is on that client's PATH. Otherwise use the absolute path to the executable.

```json
{
  "mcpServers": {
    "tastequay": {
      "command": "tastequay",
      "args": ["mcp"]
    }
  }
}
```

This minimal setup disables file imports. The plugin installer configures a dedicated inbox. Run `tastequay tools --compact` for the default schemas.

| Tool | What the agent gets |
| --- | --- |
| `taste_recall` | Up to four relevant preference and reference summaries by default, within 1,536 UTF-8 bytes |
| `taste_open` | One record, a requested field or a page of text. Images require an explicit preview request |
| `taste_action` | One operation's instructions when called with just `op`. Add `args` to run it |

Keep the project, audience and channel as separate values. Use `taste_list` with the exact project to find a saved type name, then repeat `taste_recall` with that type and the original filters. A list can include rules for other audiences. If recall shows `partial`, `check_overlap` or `has_exceptions`, inspect the relevant records before applying them.

For reference annotations, use `taste_open` with the reference ID and `part=annotations`. Use `part=preview` for media. The `annotate` action writes a new note.

Progressive disclosure keeps the default text result of each call within 2,048 UTF-8 bytes. This limit excludes images, tool schemas, prompts and the rest of the conversation. To try a read from the CLI, pipe a small JSON request into the same compact interface.

```sh
echo '{"project":"workshop","artifact_type":"poster","byte_budget":768}' | tastequay call --compact taste_recall -
```

## Where is preference memory stored?

The default location is `%LOCALAPPDATA%\TasteQuay` on Windows and `$XDG_DATA_HOME/tastequay` or `~/.local/share/tastequay` elsewhere. Set `TASTEQUAY_HOME` before installing to choose another local directory. The installer records the chosen path.

Use a separate library and operating-system permissions for confidential client work. Project names filter retrieval within a library. Anyone with access to that library can read its contents. The database and backups are unencrypted. Your host may send retrieved text or previews to its model provider.

## Check the library

```sh
tastequay stats
tastequay doctor --deep
```

For a backup, use `tastequay backup ./workshop-backup.sqlite3` with an unused filename. The snapshot includes original assets, recorded reviews and preferences.

[Source code](../src) · [MCP reference in Chinese](protocol.md) · [Verification results in Chinese](verification.md) · [MIT license](../LICENSE)
