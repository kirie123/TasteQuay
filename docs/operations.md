# 安装、迁移与日常维护

[按安装来源查看更新命令及 Pi、WorkBuddy、DeepSeek Harness 接入示例](clients/README.zh-CN.md)

## 版本升级

0.2.0 的库版本为 2。已有库建议在打开前先执行 `tastequay backup before-upgrade.sqlite3`，确认目标文件名尚未使用。结束旧客户端，更新所有宿主。第一次启动新服务或运行 stats 等打开库的命令会在事务内升级。旧程序无法打开已升级的库。需要回退时使用 0.1 和升级前的副本恢复到空目录。0.2 也支持从版本 1 的备份恢复到新目录。

备份包含反馈、附件和捕获授权。仅迁移规则时使用 [style export 和 import](feedback.md)，分享前人工检查文本。

## 选择入口

| 已有环境 | 操作 |
| --- | --- |
| 已有 Python 3.9 及以上 | 在虚拟环境中使用 `python -m pip install tastequay`。[查看支持的平台](https://pypi.org/project/tastequay/#files) |
| 已有 uv | `uvx tastequay@latest install codex` 或 `uvx tastequay@latest install claude`，按助手选择 |
| 已有 Cargo 和本机 C 工具链 | `cargo install tastequay --locked` |
| 已有可执行文件和 Codex CLI | `tastequay install codex` |
| 已有可执行文件和 Claude Code CLI | `tastequay install claude` |
| 已经克隆源码 | `cargo build --release --locked`，然后用 `target/release` 中的程序安装 |
| 想先检查文件 | `tastequay package` 只准备本地市场，输出路径和程序摘要 |
| 其他 MCP 客户端 | 将程序绝对路径作为 command，参数使用 `["mcp"]`。如需读文件，在 `mcp` 前加 `"--import-root","绝对目录"` 两个参数 |
| 只允许命令行 | `tastequay call --compact taste_recall -`，通过标准输入传入 UTF-8 JSON |

PowerShell 中若程序就在当前目录，请将下文的 `tastequay` 替换为 `.\tastequay.exe`。macOS 和 Linux 从源码编译后可使用 `./target/release/tastequay`。当前实测平台和宿主版本见[验证记录](verification.md)。

安装器调用宿主 CLI 注册本地插件。不会改写现有的宿主配置文件内容来拼接命令。请把对应的宿主 CLI 放在 PATH 上，确认 `codex plugin --help` 或 `claude plugin --help` 可用。安装后开启新会话。只保留一种安装方式，避免重复注册工具。

使用 pip 更新时执行 `python -m pip install --upgrade tastequay`，随后重新运行对应助手的插件安装命令。安装器会复制一份程序到本地运行目录。若自定义了 `CODEX_HOME`，请先确认目录存在。执行 `tastequay --version` 可以核对当前终端使用的版本。

### 手动注册

如需自行检查，可先执行 `tastequay package`，检查输出中 `marketplace` 指向的目录，再把下列路径替换为实际值。宿主接口见 [Codex 插件文档](https://developers.openai.com/plugins/build/plugins) 和 [Claude Code 插件市场文档](https://code.claude.com/docs/en/plugins/create-marketplace)。

```sh
codex plugin marketplace add "PATH_TO_MARKETPLACE"
codex plugin add tastequay@tastequay-local
```

```sh
claude plugin marketplace add "PATH_TO_MARKETPLACE"
claude plugin install tastequay@tastequay-local
```

仓库本身也包含两个市场清单。直接从仓库加载时需要提前把相同版本的 `tastequay` 放到宿主可见的 PATH 上。仓库内的静态 MCP 配置默认关闭文件导入。由程序执行 `install` 或 `package` 会自动创建专用的 `inbox` 并配置完整路径。

### 目录与作用范围

选择库的顺序为 `--home DIR`、环境变量 `TASTEQUAY_HOME`、系统用户数据目录。默认 Windows 在 `%LOCALAPPDATA%\TasteQuay`，其他平台在 `$XDG_DATA_HOME/tastequay` 或 `~/.local/share/tastequay`。使用支持文件锁的本地磁盘。避免多个设备同步一个正在使用的数据库。

```text
<home>/
  tastequay.sqlite3       数据库，运行时可能另有 -wal 和 -shm
  inbox/                  手动或由宿主放入的导入文件
  runtime/<digest>/       安装时复制的可执行文件
  agent-plugin/           本地插件、Skill 和宿主清单
```

程序生成的配置固定了当次安装的库路径。以后只改环境变量不会自动改变已有宿主注册。多个宿主可以指向共同的库。要切换库，请先在原路径注销旧插件，再使用新路径安装。多个客户需要隔离时，使用不同的系统账户或受限运行环境及独立库。不要让不受信任的程序写入运行目录和导入目录。

```sh
tastequay --home "./my-library" install codex
tastequay --home "./my-library" stats
tastequay --home "./my-library" uninstall codex
```

### 导入、展示与确认

- 调用 `session_manage` 的 `info`，核对 `home`、`import_root` 和 `executable`。只将授权使用的候选拷贝到导入目录，添加资料时传相对路径。导入的原件另存于库中。确认导入成功后可自行清理暂存副本。
- 如果宿主不展示 MCP 图片，执行 `tastequay export rev_… ./comparison.jpg`，再在对话中显示本地文件。导出原件用 `tastequay export sha256_… ./original.png`，扩展名请匹配实际格式。只允许写入新文件。
- 规则默认保留为提案。宿主支持 [MCP 表单](https://modelcontextprotocol.io/specification/2025-11-25/client/elicitation) 时，由本人检查内容并选择是否同意。否则由本人使用以下 PowerShell 命令，先浏览再单独执行确认。不要把 `--owner` 配给 Agent。

```powershell
'{"state":"proposed"}' | tastequay call taste_list -
```

```powershell
'{"preference_id":"pref_替换为真实ID"}' | tastequay --owner call taste_confirm -
```

本人可将最后的 `taste_confirm` 换为 `taste_forget` 来删除这一条偏好。该操作保留评审记录。文件、导出的历史快照、宿主聊天和日志需要分别处理。关联到偏好的评审不能随任务一并删除。未开启 `--allow-delete` 时，默认插件无权直接删除参考或绕过遗忘确认。只有本地所有者接口支持 `session_delete`。不要把系统账户权限当成仅由插件控制的权限。

## 备份与恢复演练

```sh
tastequay stats
tastequay doctor --deep
tastequay backup "./backups/library-001.sqlite3"
tastequay --home "./restored-001" restore "./backups/library-001.sqlite3"
tastequay --home "./restored-001" doctor --deep
tastequay --home "./restored-001" stats
```

1. 为每份快照使用独立的新文件名。备份包含数据库中的原始素材、缩略图、评审与偏好。暂存区、宿主配置、安装程序和已经导出的文件不包含在内。
2. 使用 SQLite 在线备份，在临时文件中校验库标识、数据库结构和外键。目标目录必须支持硬链接。已有目标或同名的 SQLite 辅助文件会阻止覆盖。不要直接复制活跃库的主文件。
3. 恢复到新目录，使用 `doctor --deep` 逐条核对文件哈希。抽查最近一期评审，确认标签和历史都可见，再决定是否切换。旧库保留。备份和数据库均未加密，敏感材料应使用加密磁盘与受控的备份位置。
4. `gc` 默认只报告没有参考或候选使用的文件数量和字节数。确认备份后，`gc --apply` 才删除这些文件。数据库可复用释放的空间，文件大小不一定马上下降。

## 升级和异常处理

升级前先备份，使用新版本的 `install` 重新注册并打开新会话。Claude Code 用户级插件可执行 `claude plugin update tastequay@tastequay-local --scope user` 刷新缓存。再通过 `taste_action` 传入 `{"op":"session_manage","args":{"action":"info"}}`，对返回的 `executable` 执行 `--version`。若版本仍旧，确认宿主与终端的程序路径、用户和数据目录相同，再考虑注销并重新安装。安装器保留用过的程序版本，避免影响仍在运行的宿主。

`tastequay uninstall codex` 或 `tastequay uninstall claude` 只注销对应宿主中的本地插件和专用市场。数据库、暂存文件和程序副本都保留。若已有同名市场指向其他来源，安装器将拒绝替换，请先检查宿主市场列表。

| 现象 | 核查 |
| --- | --- |
| 新会话找不到工具 | 检查宿主 CLI 版本、插件列表、本地市场来源及工作目录的信任状态 |
| 工具能用但没有召回 | 查看 `stats`、任务的项目名、作品类型、受众、渠道，以及规则是否已确认 |
| 导入被拒绝 | 查询 `info`。未启用导入时使用专用目录，避免直接开放整个磁盘 |
| 多次出现 `busy` | 排查其他写入者与磁盘状态。刷新本轮状态后再重试 |
| 存储错误或版本不兼容 | 保留原库和辅助文件，停止写入，先从已知完好的快照恢复到新目录 |
