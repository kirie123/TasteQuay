# TasteQuay

Use confirmed preferences for project writing and design inside your coding agent. Feedback capture is off by default. Ask to enable text-only feedback or feedback with artifacts for a named project. The agent can then record actual edits. Use capture mode off to stop. Ask explicitly to compare drafts, keep elements across candidates or continue an existing review. Only approved preferences affect future briefs. The plugin includes a skill and a local stdio MCP service. It needs no service account or listening port.

From a compiled TasteQuay executable run `tastequay install codex` or `tastequay install claude`, then start a fresh session. This installs the private local marketplace with absolute paths. If installing directly from a source marketplace instead, place the matching executable on PATH first. Choose just one installation method.

For the source-only option, make the executable available on PATH before using `/plugin install tastequay --marketplace kirie123/TasteQuay` in a compatible Claude Code host. The source configuration starts `tastequay mcp` with file import disabled. The executable installer enables a dedicated staging directory.

Try “Use TasteQuay to compare three headlines for my project. Wait for my selection before editing.” Images are supplied by the host or the user. Keep confidential data in separate libraries. Stored material sent back to your coding agent follows that host’s data handling settings.
