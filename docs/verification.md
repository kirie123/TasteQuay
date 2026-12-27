# 0.1.0 验证记录

2026-12-27 在 Windows x86-64、Core i9-13900KF、Rust 1.94.1、Node.js 24.11.1 上测试。使用独立的临时目录和虚构素材。以下数字仅描述这一台机器、这一组输入和一个 stdio 服务进程。

## 构建和回归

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

## 客户端

- Codex CLI 0.180.0-alpha.5 在独立的 `CODEX_HOME` 下完成注册、重复安装、注销。通过临时 app-server 会话查询到一个 Skill 和三个工具。实际调用召回、任务列表和评审预览。第一次返回一张带 A/B/C 的 JPEG，再传入 `if_unchanged` 后只返回短 JSON。
- Claude Code 2.1.358 在独立的 `CLAUDE_CONFIG_DIR` 下通过源码与安装后目录的 `claude plugin validate <路径> --profile directory` 校验，完成注册、启用、重复安装和注销。使用官方 MCP SDK 启动 Claude Code 本地插件缓存中登记的命令，读回上一步评审，标签一致，预览指纹和 JPEG 字节数相同。此项验证没有调用登录后的 Claude 模型。
- 两种宿主均使用过含空格和中文的本地目录。注销后重新打开原库，三份示例原件的哈希校验通过。没有在 macOS 或 Linux 上做同等的宿主验证。

### 可选的 SDK 互操作测试

以下工具只用于开发测试。产品运行时不需要 Node、npm 包或网络。项目根目录下执行以下 PowerShell 命令。

```powershell
npm.cmd install --prefix ./target/sdk-test --ignore-scripts --no-audit --no-fund --no-save @modelcontextprotocol/sdk@1.32.3 ajv@8.21.0
$env:NODE_PATH=(Resolve-Path target/sdk-test/node_modules).Path
node tests/sdk.cjs target/release/tastequay.exe compact
node tests/sdk.cjs target/release/tastequay.exe full
```

[脚本](../tests/sdk.cjs) 读取实际生成的 `.mcp.json`，用两个客户端分别走默认模式的 3 个入口和完整模式的 11 个工具。验证参数 Schema、盲评合成图与导出的文件字节相同、跨客户端续改、提案不可见、拒绝、确认和遗忘。确认表单由测试客户端模拟。该用例验证协议和数据流，无法衡量模型的审美能力或遵循 Skill 的概率。

## 上下文开销

在同一个版本上分别执行 `tastequay tools --compact` 和 `tastequay tools`，去掉终端末尾换行后按 UTF-8 字节计。两种工具目录分别为 **2,086 字节**与 **11,602 字节**。默认目录少约 82%。该比较不包含宿主如何重写、延迟加载、缓存工具定义的影响，不能直接推算 token 或费用。

默认召回预算为 1,536 字节，允许调至 512–2,048 字节。测试验证 JSON 转义、中文、换行和表情不会造成跨页丢失。程序不会截断序列化后的 JSON。显式请求的图片按独立的媒体内容返回，不在文字预算内。

## 性能与进程资源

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
