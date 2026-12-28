<img src="plugins/tastequay/.claude-plugin/icon.png" align="right" width="76" height="76" alt="TasteQuay">

# TasteQuay · 大模型品味层

[English](README.md) · **简体中文** · [在线试选海报](https://kirie123.github.io/TasteQuay/) · [安装](#安装) · [试一次比稿](#试一次比稿) · [MCP 接口](docs/protocol.md)

**怎样让大模型记住你的品味？从告诉它为什么选这一稿开始。**

TasteQuay 是给 **Codex 和 Claude Code** 使用的开源 AI 品味层（AI Taste Layer）。通过本地 MCP 服务和 Agent Skill，你可以并排比较海报和文案、批注参考素材，让 AI 在新会话里沿用你确认过的设计偏好和写作风格。

> 用 B 的单据做主图，配色沿用 A。以后这个项目的海报都用一个具体问题开头，这样客户一眼就能看出和自己有什么关系。

这句话包含两种决定。单据和配色只影响这次改稿。用问题开头是你希望复用的写作偏好，确认后才会在同一项目里生效。换一个 Agent 接手时，它能找到原稿、你保留的部分和选择的理由。

![TasteQuay 海报比稿示例。A 是米色信封，B 是标出两项待核对信息的询价单，C 是把三段对话整理成一页的蓝色海报](docs/comparison.jpg)

*这是内置示例的一次实际导出。每轮盲评会打乱顺序，同一轮中的 A、B、C 始终对应同一份作品。*

## AI 品味层怎么用？

假如你喜欢 B，因为它把缺失的规格和交期直接标在单据上。换一个项目时，你可能想沿用“把问题画出来”这个设计思路，同时换掉绿色背景和单据版式。

| 你说的话 | 下次创作时如何使用 |
| --- | --- |
| “这张用 B，底色换成米色。” | 作为这次改稿的要求，只在本轮任务中使用。 |
| “以后 workshop 面向销售负责人的海报，用一个真实问题开头，因为读者能马上判断是否与自己有关。” | 提出一条带理由和范围的偏好，由你本人确认后才参与召回。 |
| “这次是联合活动，保留主办方原题。” | 当前要求优先，后续任务仍可使用原来的规则。 |

下次要写一张报价核对海报，同一条偏好可以把“报价核对工作坊”变成“三家供应商的报价，差在哪一项？”。这是写法示例。TasteQuay 负责保存和检索，具体作品由 Agent 和你使用的创作工具生成，无需微调大模型。

[打开中文指南，试选三张海报并查看不同的选稿理由](https://kirie123.github.io/TasteQuay/#compare)

## 一句「太突兀了」，能留下什么？

是配色太亮，标题太大，还是人物抢了画面？开启项目反馈后，Agent 可以把你的原话和它的推测分开存，再关联修改稿。另一个作品也出现同类反馈时，你可以对照两次原稿，再决定是否值得成为长期规则。

默认关闭。用 `tastequay capture workshop feedback` 允许记录文字，`artifacts` 允许同时附上作品。用 `tastequay capture workshop off` 停止记录。服务只处理 Agent 提交的内容，不监听聊天。[反馈、证据与分享](docs/feedback.md)

## 安装

下面两种安装方式选一种即可。Codex 和 Claude Code 支持带 Skill 的插件。使用 Pi、WorkBuddy、DeepSeek Harness 或其他 stdio 客户端时，可按[直接接入 MCP 的步骤](docs/clients/README.zh-CN.md#只接-mcp)配置。

| 来源 | 安装命令 | 环境要求 |
| --- | --- | --- |
| [PyPI](https://pypi.org/project/tastequay/) | `python -m pip install tastequay` | Python 3.9 及以上，平台支持见下文 |
| [crates.io](https://crates.io/crates/tastequay) | `cargo install tastequay --locked` | Rust 1.91 及以上和 C 编译工具链 |

PyPI 提供编译好的命令行程序，支持 Windows x64、搭载 Intel 或 Apple 芯片的 Mac，以及使用 glibc 2.28 及以上的 Linux x64 和 ARM64。通过 pip 安装无需 Rust。安装后在终端运行 `tastequay`，包中不含 Python 导入接口。

**从 0.1 升级时**，先用 `tastequay backup before-upgrade.sqlite3` 备份已有库。0.2 首次打开时会升级数据库，旧版无法继续使用新库。请先关闭旧会话，再更新共用这个库的所有助手。

按使用的宿主执行安装命令。需要跨 Agent 续改时，可以在同一个系统账户下分别安装两个插件。

| 宿主 | 已通过 pip 或 Cargo 安装 | 已有 Windows 程序，在其所在目录运行 |
| --- | --- | --- |
| Codex | `tastequay install codex` | `.\tastequay.exe install codex` |
| Claude Code | `tastequay install claude` | `.\tastequay.exe install claude` |

**已有 uv？** 可跳过上面两步，直接运行 `uvx tastequay@latest install codex` 或 `uvx tastequay@latest install claude`。

**更新时**，在原环境执行 `python -m pip install --upgrade tastequay` 或重跑 Cargo 命令，再执行一次对应的插件安装命令。用 uvx 时直接重跑带 `@latest` 的命令。Claude Code 还需[刷新插件缓存并核对版本](docs/clients/README.zh-CN.md)。

安装后新开一个会话。插件名为 `tastequay@tastequay-local`，内置 Skill、stdio MCP 服务和本地 SQLite 数据库。创作和展示都在现有的 Agent 对话里完成，无需另开网页或为 TasteQuay 配置模型密钥。

安装器会在用户数据目录保存一份程序副本，注册本地插件市场。只想检查安装内容时执行 `tastequay package`。[手动接入、更新、卸载和备份](docs/operations.md)

## 试一次比稿

普通创作默认只读。比如“用 TasteQuay 按 workshop 项目的习惯给播客写三道采访题”，会直接交付三道题。想比较同一件作品的不同方案时，明确说要选稿。

> 用 TasteQuay 帮我给「询价整理工作坊」写三版邀请标题，项目名用 workshop。分别突出客户问题、现场演示和交付物。按 A/B/C 展示，等我选。

> 以 B 为底稿，把 A 里那句提问放到最前面。删掉“效率翻倍”，再给我两版。

> 第二版定稿。以后这个项目发给销售负责人的邀请都先说现场要解决的事，别用空泛的承诺。只记在这个项目里。

1. Agent 用自己的创作工具产出候选并提交。图片可以合成带字母的对比图，文字可直接比稿。
2. 每次选择都关联到当时的作品。组合不同方案会开启新一轮，保留原图、批注和父稿关系。
3. 最后一句可以形成一条待确认规则。人确认后，下次相同场景才会召回。单独一句“选 B”不会修改长期偏好。
4. 在另一个使用同一库的 Agent 里试试“用 TasteQuay 继续 workshop 上次的改稿，先告诉我保留了什么”。不需要粘贴原聊天记录。

也可说“把这张图存为 workshop 的参考，只借鉴上半部的标题层级，备注配色不适用”。参考资料可带来源、标签、局部区域、行号或时间段。素材授权与生成能力由用户和宿主提供。

## 渐进式披露如何控制 Agent 上下文

默认只注册三个工具。日常调用不用把完整文档、历史选择和素材库塞进上下文。

| 工具 | 首次拿到什么 | 什么时候继续 |
| --- | --- | --- |
| `taste_recall` | 当前项目和作品类型下的规则与参考摘要，默认合计最多 4 条、1,536 字节 | 需要理由、有例外或摘要不全时，按 ID 打开 |
| `taste_open` | 一条记录的摘要 | 指定字段、分页读正文或显式请求一次 `preview` |
| `taste_action` | 只传 `op` 时得到该操作的用法 | 带上 `args` 才执行，例如提交候选或记录反馈 |

默认模式单次工具结果的 JSON 正文上限为 2,048 个 UTF-8 字节。图片单独返回，重复请求可以带上 `if_unchanged`。这个上限只约束工具返回的文字，不能限制宿主的整个对话或图片消耗。[渐进式披露与接口示例](docs/protocol.md)

## 离线导出海报对比图

以下 PowerShell 示例只用自带素材，在一个新的临时目录生成待评审的海报和对比图。正式库不会被修改。若使用 Cargo 安装，把命令中的 `.\tastequay.exe` 换成 `tastequay`。

```powershell
$demo = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$review = .\tastequay.exe --home $demo demo | ConvertFrom-Json
.\tastequay.exe --home $demo export $review.review_id (Join-Path $demo 'comparison.jpg')
```

## 数据和适用范围

- 数据保存在本机 SQLite 中，可离线搜索、备份和恢复。多个受信任客户端可在同一台机器共用一个库。不同客户的保密数据请使用不同的库和系统权限。项目名只用于筛选。数据库和备份没有加密，使用 `tastequay backup` 时请指定新的文件名。
- 传给宿主的文字与预览受宿主的数据政策和模型配置影响。请先脱敏。TasteQuay 不会自动抓取外链、训练模型、自动发布作品或获取其他会话。
- 支持文字与图片比稿。音视频可保存原件并做时间标注，播放或转码需借助宿主。大文件建议留在原处，存放摘要与可用片段。

[架构和边界](docs/architecture.md) · [接口](docs/protocol.md) · [运维](docs/operations.md) · [验证方法和结果](docs/verification.md) · [MIT © 2026 kirie123](LICENSE)
