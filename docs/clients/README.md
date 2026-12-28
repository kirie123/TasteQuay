# Update TasteQuay or connect another agent

[简体中文](README.zh-CN.md) · [First install](../../README.md#install) · [MCP tools](../quickstart.md#mcp-setup) · [Backup and recovery](../operations.md)

## Update an existing installation

Close the assistants that use this library. When upgrading from 0.1, run `tastequay backup before-upgrade.sqlite3` with the old executable and an unused file name. Version 0.2 migrates the library on first open. Keep the backup private and update all clients that use it.

**Codex and Claude Code plugins** run a copy of the program. First update the CLI using the same installation method and environment. Then refresh each plugin you use.

| Installed with | Update the CLI |
| --- | --- |
| pip | `python -m pip install --upgrade tastequay` |
| Cargo | `cargo install tastequay --locked` |
| uv tool | `uv tool upgrade tastequay` |

| Plugin | Refresh after updating the CLI | If you use uvx, skip the table above and run this instead |
| --- | --- | --- |
| Codex | `tastequay install codex` | `uvx tastequay@latest install codex` |
| Claude Code | `tastequay install claude` | `uvx tastequay@latest install claude` |

For an existing Claude Code user installation, refresh the cached plugin and its version record after the install step.

```sh
claude plugin update tastequay@tastequay-local --scope user
```

Open a new session. `tastequay --version` checks your shell's copy. To check the copy the plugin actually runs, ask the agent for the `session_manage` info operation and run that executable with `--version`. No need to uninstall or delete the library.

**Direct MCP clients** start the executable themselves. Update it in place using the first table, then restart the MCP connection. If you moved the executable, change the configured path.

## Connect without a plugin

Install the CLI once using the [installation table](../../README.md#install). Skip the plugin step. Use `tastequay` as the command and `["mcp"]` as its arguments. This registers three tools and leaves file imports disabled. The native plugins for Codex and Claude Code also include a Skill and a managed inbox. Avoid a second registration in the same client.

| Client | One-time setup |
| --- | --- |
| Codex | `codex mcp add tastequay -- tastequay mcp` |
| Claude Code | `claude mcp add --transport stdio --scope user tastequay -- tastequay mcp` |
| Pi | `pi mcp add tastequay -- tastequay mcp` |

Run `pi mcp list` to check the [Pi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md) connection and `/reload` in an existing session. Inspect an existing server before reusing its name. A new entry can replace custom paths and permissions.

## WorkBuddy

Open [custom connectors](https://cloud.tencent.com/document/product/409/134704) and configure MCP. For a JSON editor, use [mcp.json](mcp.json). Merge only the `tastequay` entry into an existing `mcpServers` map. A [connector package](https://open.workbuddy.cn/docs/connector) takes a single server. For a form, enter the fields separately.

| Field | Value |
| --- | --- |
| Server name | `tastequay` |
| Transport | `stdio` |
| Command | `tastequay` |
| Arguments, one per field | `["mcp"]` |

The server runs locally without a separate bridge or service key. The JSON launch command passed tool discovery and a query. The WorkBuddy desktop UI remains untested.

## DeepSeek Harness

In Web or Desktop, add a local server in MCP settings using the same fields. The executable and library must be on the machine running Harness. For a custom Cordis composition, merge the single row in [cordis.yml](cordis.yml) into the base list. Keep other rows intact. Use this entry in the base composition only. Avoid registering the same server through both methods.

The default mode exposes tools such as `mcp__tastequay__taste_recall`. To load definitions [on demand](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/mcp/mcp-client/README.md) on supported versions, add this line under `config`, next to `args`.

```yaml
toolLoading: on-demand
```

The agent sees brief descriptions. It can call `mcp__tastequay__load_tools` with `{"tools":["taste_recall"]}` to load just the query tool. This saves context and does not change permissions. Both modes were tested with the official MCP client. The full desktop application was outside that check.

## Check the connection

If your desktop app cannot find the program, run `(Get-Command tastequay -CommandType Application | Select-Object -First 1).Source` in PowerShell or `command -v tastequay` on macOS or Linux in the environment where you installed it. Use the absolute executable path as `command`. Leave the arguments separate. If more than one copy is installed, check the one your host uses.

`tastequay tools --compact` should list `taste_recall`, `taste_open` and `taste_action`. Try a new project first to avoid sharing prior material with a new model.

> Use taste_recall to look up poster preferences for the demo project. If there are none, stop without creating a preference.

An empty result can be a successful query. To share reviews, use the same trusted `TASTEQUAY_HOME` across clients. The agent can record feedback. A person chooses drafts and approves durable preferences.
