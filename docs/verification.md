# TasteQuay 验证记录

## 0.2.0 · 2026-12-28

### 发布包与安装

- [crates.io 0.2.0](https://crates.io/crates/tastequay/0.2.0) 的包摘要与本地预检一致。使用官方源重新安装，核对程序版本与默认工具列表。
- [PyPI 0.2.0](https://pypi.org/project/tastequay/0.2.0/#files) 的五个 Wheel 均已从公开下载地址取回，逐一计算的 SHA-256 与[发布工作流](https://github.com/kirie123/TasteQuay/actions/runs/52250963098)的构建结果一致。PyPI 记录的发布源为本仓库的 `publish.yml` 和 `pypi` 环境。
- Windows x64、Python 3.12 上使用独立环境、关闭缓存，分别用 pip 和 uvx 从 PyPI 安装并注册 Codex 插件。安装后的程序与受测 Wheel 中的程序逐字节相同。使用生成的 MCP 配置验证启动、默认三个工具及首次召回。

### 升级与其他客户端

- 在隔离目录中给 Codex 和 Claude Code 安装 0.1.1，创建带图评审并备份。用 uvx 更新到 0.2.0 后，原评审 ID 仍可用，导出图片逐字节相同，深度检查通过。Claude Code 2.1.358 的 MCP 已运行新版，但插件列表一度仍显示 0.1.1。执行[用户级插件更新](clients/README.zh-CN.md)后，版本记录与运行目录一致。
- 在 Windows x64 上用两个 CLI 注册直接 stdio 服务并检查启动参数，Claude Code 返回已连接。Pi 1.12.0 的 `pi mcp list` 列出 3 个工具。DeepSeek Harness 官方 MCP 客户端 0.4.0-rc.1 在测试用工具注册表中通过默认和按需两种模式调用 `taste_recall`，断开后注册清空。
- [连接器 JSON](clients/mcp.json) 可以拉起进程、列出工具并完成首次检索。尚未在 WorkBuddy 或 DeepSeek Harness 完整桌面界面中验证，也未使用在线模型评估自动调用率。

### 功能与负载

本机测试使用 Windows x86-64 和 Rust 1.94.1。下文的负载数据来自隔离的合成测试，时间包含本机进程通信，不能外推到其他机器或真实素材分布。

- `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、调试和发行模式各 55 项测试通过。覆盖版本 1 快照升级和回滚、8 客户端重试、原生授权、纠正反馈、证据源去重、过期与并发替换、向量过滤、分享包导入回滚。见[反馈测试](../tests/feedback.rs)和[范围与分享](../tests/style.rs)。
- [五个平台的构建与测试](https://github.com/kirie123/TasteQuay/actions/runs/52249593609)覆盖 Windows x64、macOS Intel 和 Apple 芯片、Linux x64 和 ARM64。每个平台从本机 Wheel 离线安装后，检查两个插件清单，启动服务并运行首次召回。另在 Windows 隔离宿主目录中实际注册两个插件，用 Codex 的 MCP 命令写入反馈，由 Claude Code 的 MCP 命令关联修改，再由前者读取。此项验证的是插件与本地库的协作，未评测大模型在真实任务中是否主动选择工具。
- [双客户端 SDK](../tests/sdk.cjs) 验证默认 3 个入口及可选 13 个直接工具。用 maturin 1.17.1 构建 Windows Wheel，在全新虚拟环境[离线安装](../tests/wheel.py)，核查两个宿主清单、stdio 初始化、工具列表、首次查询和完整性。Twine 7.0.0 严格检查通过。
- `node tests/soak.cjs target/release/tastequay.exe 25000 compact 1500` 测试 1,500 个引用、12 条有效规则，预热 500 次。召回 P50 / P95 为 1.34 / 1.51 毫秒。每 2,500 次采样的句柄数均为 70，首次和末次采样工作集约为 9.44 和 9.85 MiB。短期采样不能排除长期泄漏。
- `python tests/feedback_load.py target/release/tastequay.exe 4000` 验证 4,000 次反馈、4,000 次改稿、2,000 个 256 维向量。10,451 次协议调用后数据库检查通过。召回、提炼与相似度查询 P95 分别为 2.37、10.13 和 12.14 毫秒。压力测试发现参考素材会挤占主动请求的反馈，修正后按规则、观察、参考交替返回，并验证 512 字节预算。向量是合成值，该测试不衡量模型的语义质量。

## 0.1.1 · 2026-12-27

Windows x86-64，Rust 1.94.1，Node.js 24.11.1。使用独立库和虚构素材。没有更改数据库结构或添加运行时依赖。下方保留 0.1.0 的环境、复现命令和测试数据。

### 回归结果

格式、Clippy 和发行构建通过。调试版与发行版各通过 **42 项 Rust 测试**，包括 [精简接口 16 项](../tests/disclosure.rs)、[工作流 13 项](../tests/workflow.rs)、[存储和打包 6 项](../tests/storage.rs)、[协议 6 项](../tests/protocol.rs) 和 [恢复 1 项](../tests/recovery.rs)。

| 检查 | 结果 |
| --- | --- |
| 小预算召回 | 同范围两条带例外的长标题规则。在 512 字节预算下，旧版返回 190 字节，只有一条引用且缺少两项提示。新版返回 390 字节，两条引用都保留 `check_overlap` 和 `has_exceptions`。1,536 字节预算下返回 1,195 字节。 |
| 字节边界 | 另一组含中文、表情和转义符的测试遍历 512–2,048 的 1,537 个整数预算，验证最小引用、可选标签、提示和序列化长度。条件改变时，保留相同 ID 的规则也能清除过期的重叠提示。 |
| 范围和分页 | 短受众、渠道与详情一致。超长范围有 `scope_partial`，逐页取回全部 ID。个人与项目规则按适用范围命中，未确认提案不参与召回。 |
| 参数和版本 | `constraints` 与 `exceptions` 传数组、`round` 缺失或错误时，返回字段及期望类型。8 个客户端同时提交不同候选得到 2–9 各一次。相同投稿重试不递增，旧版本冻结被拒绝。 |
| 批注 | 精简 `get` 返回数量和读取提示，`taste_open` 按需返回内容。无 `mark` 的写入报错，已有批注数保持为 1。 |
| 本人确认 | 未声明表单能力时返回 `isError=true` 和 `forbidden`。有表单能力时发出 `elicitation/create`，未作答的提案仍为 `proposed`。 |

[SDK 双客户端测试](../tests/sdk.cjs) 覆盖 3 个默认入口与 11 个完整工具，验证两种模式的提交回执、陈旧版本拒绝、盲评预览、跨客户端续改、范围、批注和本人确认。工具目录分别为 2,212 和 11,762 个 UTF-8 字节，默认目录约小 81%。

### 安装与实际使用

- 在独立的 `CODEX_HOME` 和新库中，用 Codex CLI 0.180.0-alpha.5 从 0.1.0 升级至 0.1.1。新会话发现一个 Skill、三个工具。程序、主说明、进阶说明和入口元数据的哈希一致。成功打开旧评审的三张稿件组成的预览，重复请求命中 `etag`。两个插件清单的版本与程序一致。此版本未重新验证其他宿主的原生安装流程。
- 一次独立的 Agent 试用使用随包 Skill 和隔离的 CLI 客户端。请求三道采访题只触发一次检索和一次详情读取。随后明确要求盲选，生成两份候选，按版本 3 冻结，选择 B 后只记录本次决定。查历史时按项目查找参考并读取批注。作品类型“海报”查空后，仅列出同项目已确认规则，以 `poster` 重查，项目、受众、渠道和任务保持不变。
- 这次试用验证了五轮具体请求的工具轨迹。模型是否主动遵循说明、是否向人展示图片和确认表单，仍取决于宿主及模型。不能据此推算整体误触发率。

### 进程资源

使用 [压测脚本](../tests/soak.cjs) 预热 500 次，每组采样 11 次。两次运行均通过 `doctor --deep`，句柄数始终为 71。

| 测量项 | 50,000 次混合读写 | 100,000 次固定库只读 |
| --- | ---: | ---: |
| 结束时参考数 / 已确认偏好 | 2,424 / 0 | 5,000 / 12 |
| 召回 P50 / P95 | 1.070 / 1.715 ms | 3.327 / 5.901 ms |
| 最大文字结果 | 776 字节 | 845 字节 |
| 峰值工作集 | 17.91 MiB | 20.29 MiB |
| 结束时工作集 | 10.55 MiB | 13.24 MiB |
| 通过深度检查的原件 | 2,427 | 5,003 |

混合组计时阶段写入 2,400 份文字参考，工作集随库增长。固定库组从第 4 万次起峰值保持不变。单机短时采样不足以排除内存泄漏，其他进程的负载也会影响延迟。

## 0.1.0 历史验证

2026-12-27 在 Windows x86-64、Core i9-13900KF、Rust 1.94.1、Node.js 24.11.1 上测试。使用独立的临时目录和虚构素材。以下数字仅描述这一台机器、这一组输入和一个 stdio 服务进程。

### 构建和回归

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --release --locked
cargo build --release --locked
```

| 测试文件 | 数量 | 重点 |
| --- | ---: | --- |
| [workflow.rs](../tests/workflow.rs) | 12 | 盲评、跨轮次保留、并发冲突、偏好适用范围、备份防覆盖 |
| [storage.rs](../tests/storage.rs) | 6 | 导入路径、图片限制、损坏检测、安装器幂等 |
| [protocol.rs](../tests/protocol.rs) | 6 | 版本协商、确认回调、拒绝与异常输入恢复 |
| [disclosure.rs](../tests/disclosure.rs) | 9 | 最小预算、按字段分页、长中文与表情、跨客户端续改、重复预览抑制 |
| [recovery.rs](../tests/recovery.rs) | 1 | 在线快照、未确认时终止子进程、恢复后继续评审 |
| **总计** | **34** | 全部通过 |

额外重复了 40 轮由 8 个客户端同时打开一个全新库的用例。每轮都成功记录 8 个任务并通过完整性检查。

### 客户端

- Codex CLI 0.180.0-alpha.5 在独立的 `CODEX_HOME` 下完成注册、重复安装、注销。通过临时 app-server 会话查询到一个 Skill 和三个工具。实际调用召回、任务列表和评审预览。第一次返回一张带 A/B/C 的 JPEG，再传入 `if_unchanged` 后只返回短 JSON。
- Claude Code 2.1.358 在独立的 `CLAUDE_CONFIG_DIR` 下通过源码与安装后目录的 `claude plugin validate <路径> --profile directory` 校验，完成注册、启用、重复安装和注销。使用官方 MCP SDK 启动 Claude Code 本地插件缓存中登记的命令，读回上一步评审，标签一致，预览指纹和 JPEG 字节数相同。此项验证没有调用登录后的 Claude 模型。
- 两种宿主均使用过含空格和中文的本地目录。注销后重新打开原库，三份示例原件的哈希校验通过。没有在 macOS 或 Linux 上做同等的宿主验证。

#### 可选的 SDK 互操作测试

以下工具只用于开发测试。产品运行时不需要 Node、npm 包或网络。项目根目录下执行以下 PowerShell 命令。

```powershell
npm.cmd install --prefix ./target/sdk-test --ignore-scripts --no-audit --no-fund --no-save @modelcontextprotocol/sdk@1.32.3 ajv@8.21.0
$env:NODE_PATH=(Resolve-Path target/sdk-test/node_modules).Path
node tests/sdk.cjs target/release/tastequay.exe compact
node tests/sdk.cjs target/release/tastequay.exe full
```

[脚本](../tests/sdk.cjs) 读取实际生成的 `.mcp.json`，用两个客户端分别走默认模式的 3 个入口和完整模式的 11 个工具。验证参数 Schema、盲评合成图与导出的文件字节相同、跨客户端续改、提案不可见、拒绝、确认和遗忘。确认表单由测试客户端模拟。该用例验证协议和数据流，无法衡量模型的审美能力或遵循 Skill 的概率。

### 上下文开销

在同一个版本上分别执行 `tastequay tools --compact` 和 `tastequay tools`，去掉终端末尾换行后按 UTF-8 字节计。两种工具目录分别为 **2,086 字节**与 **11,602 字节**。默认目录少约 82%。该比较不包含宿主如何重写、延迟加载、缓存工具定义的影响，不能直接推算 token 或费用。

默认召回预算为 1,536 字节，允许调至 512–2,048 字节。测试验证 JSON 转义、中文、换行和表情不会造成跨页丢失。程序不会截断序列化后的 JSON。显式请求的图片按独立的媒体内容返回，不在文字预算内。

### 性能与进程资源

```sh
node tests/soak.cjs target/release/tastequay.exe 50000 compact
node tests/soak.cjs target/release/tastequay.exe 100000 compact 5000
```

[脚本](../tests/soak.cjs) 在 `target/soak-*` 中建立独立库，预热 500 次，逐个发起 stdio 请求。每完成 10% 采一次子进程资源。结果和各采样点保存在该目录的 `report.json`，不含真实用户数据。总时长含进程采样，不含建库、预热及最后的深度校验。

| 测量项 | 混合写入 | 固定数据只读 |
| --- | ---: | ---: |
| 计时调用次数 | 50,000 | 100,000 |
| 总时间 | 38.331 秒 | 110.888 秒 |
| 结束时参考条目 / 确认偏好 | 2,424 / 0 | 5,000 / 12 |
| 召回 P50 / P95 | 1.137 / 1.884 ms | 3.418 / 4.891 ms |
| 合成图 P95 | 48.085 ms | 48.921 ms |
| 最大结果正文 | 776 字节 | 791 字节 |
| 读写进程峰值工作集 | 17.84 MiB | 20.54 MiB |
| 结束时工作集 | 10.53 MiB | 13.11 MiB |
| 全部 11 个采样点的句柄数 | 70 | 70 |
| 深度检查的原件数 | 2,427 | 5,003 |

两组均有三份示例海报，包含规则与参考召回、评审摘要、任务列表、打开任务和合成图片。第一组计时内新增 2,400 条文字参考，工作集随写入增长。第二组在计时前预置固定资料，测量阶段包含 25,000 次召回和 200 次合成，工作集采样范围约 12.32–13.21 MiB，峰值从第 4 万次起持平。两组均通过 `doctor --deep`。

没有观察到固定库下的工作集或句柄数持续单向增长。有限时间内的单进程压测不能证明不存在内存泄漏。大图批量导入、超大库、慢磁盘、多个宿主同时操作时的资源使用和尾延迟需按实际场景重测。
