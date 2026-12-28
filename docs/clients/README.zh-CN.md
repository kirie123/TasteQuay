# 更新 TasteQuay 与接入其他助手

[English](README.md) · [首次安装](../../README.zh-CN.md#安装) · [迁移和恢复](../operations.md) · [验证记录](../verification.md)

## 已经装好了，怎样升级？

先退出使用这个库的助手。**从 0.1 升级时**，先用旧版执行 `tastequay backup before-upgrade.sqlite3`，文件名要尚未使用。备份里有私人素材，妥善保管。0.2 首次打开时会升级数据库，共用同一个库的助手都要更新。

**通过插件接入的 Codex 和 Claude Code 会运行一份程序副本。** 先按原来的安装方式更新终端里的程序，再刷新你用到的插件。

| 安装来源 | 在原环境更新 |
| --- | --- |
| pip | `python -m pip install --upgrade tastequay` |
| Cargo | `cargo install tastequay --locked` |
| uv tool | `uv tool upgrade tastequay` |

| 插件 | 更新程序后执行 | 用 uvx 时直接执行这一列，跳过上表 |
| --- | --- | --- |
| Codex | `tastequay install codex` | `uvx tastequay@latest install codex` |
| Claude Code | `tastequay install claude` | `uvx tastequay@latest install claude` |

Claude Code 的用户级插件还可能显示旧版本。装好新版后，用这条命令刷新插件缓存和版本记录。

```sh
claude plugin update tastequay@tastequay-local --scope user
```

重新打开助手，开始新会话。`tastequay --version` 显示终端版本。要核实插件正在使用哪个程序，可以让助手查看 `session_manage` 的 `info`，对返回的程序路径运行 `--version`。升级无需清空数据库。

**直接通过 MCP 接入**的客户端会启动配置里的程序。按上表在原位置更新，重启连接即可。只有程序位置变化时才需要改路径。

## 只接 MCP

按[安装说明](../../README.zh-CN.md#安装)装好命令行程序，跳过插件安装。命令填 `tastequay`，参数填 `["mcp"]`。这会开放三个工具，默认关闭文件导入。Codex 和 Claude Code 原生插件另带 Skill 和专用收件箱。同一个助手只选一种方式。

| 助手 | 只在首次接入时执行 |
| --- | --- |
| Codex | `codex mcp add tastequay -- tastequay mcp` |
| Claude Code | `claude mcp add --transport stdio --scope user tastequay -- tastequay mcp` |
| Pi | `pi mcp add tastequay -- tastequay mcp` |

[Pi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/mcp.md) 可用 `pi mcp list` 确认连接。已有会话里执行 `/reload`。添加同名服务前先检查旧配置，以免覆盖自定义路径和权限。

## WorkBuddy

在[自定义连接器](https://cloud.tencent.com/document/product/409/134704)里选择「配置 MCP」。支持 JSON 输入时，使用 [mcp.json](mcp.json)。已有 `mcpServers` 时，只合并里面的 `tastequay` 条目，保留其他服务。制作[连接器包](https://open.workbuddy.cn/docs/connector)时，一个包只放一个服务。使用表单时分别填入下表的值。

| 字段 | 值 |
| --- | --- |
| 服务名 | `tastequay` |
| 传输 | `stdio` |
| 命令 | `tastequay` |
| 参数（逐项填写） | `["mcp"]` |

这里使用已安装的本地程序，无需额外的转接工具或服务密钥。已验证这份 JSON 可以启动服务、枚举工具并执行查询，尚未在 WorkBuddy 桌面界面内完成验证。

## DeepSeek Harness

Web 或桌面版在 Settings 的 MCP 管理页添加本地服务，字段沿用上表。程序和资料目录都要位于运行 Harness 的机器上。如果自行维护 Cordis 组合，将 [cordis.yml](cordis.yml) 中的一条记录并入已有列表。同一服务只选一种方式，保留原有配置。该片段适用于基础组合，不能直接用作补丁文件。

默认公开 `mcp__tastequay__taste_recall` 等工具。要节省上下文，可在支持[按需加载](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/mcp/mcp-client/README.zh.md)的版本中，把下列一行放在 `config` 内，与 `args` 对齐。

```yaml
toolLoading: on-demand
```

此时助手先看到工具摘要，可通过 `mcp__tastequay__load_tools` 传入 `{"tools":["taste_recall"]}`，只加载这次查询所需的定义。按需加载不限制权限。已通过官方 MCP 客户端验证两种模式，未测试整个桌面应用。

## 接入后怎样检查

如果桌面应用找不到命令，在装好程序的终端运行 Windows PowerShell 的 `(Get-Command tastequay -CommandType Application | Select-Object -First 1).Source`，或 macOS / Linux 的 `command -v tastequay`。将返回的绝对路径填入 `command`，参数单独填写。若看到多个版本，核对助手实际使用的那个路径。

`tastequay tools --compact` 应列出 `taste_recall`、`taste_open` 和 `taste_action`。先用一个新项目试读，避免把旧资料发给新接入的模型。

> 请用 taste_recall 查询 demo 项目的 poster 偏好。如果没有记录就停下，不要新建偏好。

空结果也能证明服务可用。需要共享材料时，让几个助手指向同一个可信的 `TASTEQUAY_HOME`。接入会让助手具备记录反馈的能力，选稿和长期偏好确认仍需本人决定。
