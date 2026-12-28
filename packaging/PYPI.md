# TasteQuay

What did you mean by “keep B, but use the opening from A”? TasteQuay keeps the drafts, your words and the parts you selected. An agent can find the original decision and reuse preferences you have explicitly approved.

The package installs the native **tastequay** CLI and local MCP server. It has no Python import API or runtime Python dependencies. A compatible wheel includes the compiled executable and plugin files.

```sh
python -m pip install tastequay
tastequay --version
```

Choose the plugin-capable host CLI you use, then start a fresh session.

```sh
tastequay install codex
# or
tastequay install claude
```

You can also run `uvx tastequay install codex`. For a different MCP client, use `tastequay mcp` over stdio. The default server exposes three tools for recall, detail and actions.

Try asking your agent to compare three invitation headlines for a workshop. After choosing one, tell it which parts should carry over to future invitations. Only confirmed rules guide future drafts. Optional project feedback capture is off by default. No background conversation monitoring or external model service is required.

Upgrading from 0.1? Back up your library before its first use with 0.2. Update each plugin and restart your hosts. A migrated library requires 0.2 or newer.

[Quickstart](https://github.com/kirie123/TasteQuay/blob/main/docs/quickstart.md) · [中文指南](https://kirie123.github.io/TasteQuay/) · [Source](https://github.com/kirie123/TasteQuay)
