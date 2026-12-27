# TasteQuay

**让 Agent 记住你为什么选这一稿。**

Compare real drafts in chat and reuse the preferences you confirm across coding agents.

用 Codex 做了三张海报。你选中 B 的标题，想保留 A 的配色，又不想让下一次招聘海报也跟着变橙。TasteQuay 把**这轮改稿**和**以后沿用的偏好**分别保存。换个会话，甚至换到 Claude Code，仍能找到原稿、选中了哪些部分、判断的理由和适用范围。

一个可执行文件内置 Skill、stdio MCP 服务和本地数据库。创作和展示都在现有的 Agent 对话里完成。运行时无需另开网页、申请账号、配置模型密钥或启动常驻服务。

![询价整理工作坊的三个真实候选，按一次盲评的标签顺序排列](docs/comparison.jpg)

*上图由内置示例的三张 PNG 合成。新建盲评时顺序会打乱，同一轮的字母始终对应同一份作品。*

## 安装

准备支持插件的 `codex` 或 `claude` 命令行。已有本机的 TasteQuay 可执行文件时，在其所在目录运行一条命令即可。下面使用 Windows PowerShell。

```powershell
.\tastequay.exe install codex
```

需要在 Claude Code 中共用同一份库时再执行 `.\tastequay.exe install claude`。安装后开一个新会话。如果宿主提示信任或启用插件，请核对本地来源。插件名为 `tastequay@tastequay-local`。

从源码安装需要 Rust 1.91 或更新版本和本机 C 工具链。先编译，然后按所用宿主选择 `install codex` 或 `install claude`。

```sh
cargo install --git https://github.com/kirie123/TasteQuay --locked
tastequay install codex
```

安装器把程序和插件放到当前用户的数据目录，注册到宿主的本地插件市场。程序用绝对路径启动，原始下载目录可以移动。仅想查看安装内容时执行 `tastequay package`，它不会注册插件。[手动接入、更新、卸载和备份](docs/operations.md)

## 第一轮，直接在对话里试

> 用 TasteQuay 帮我给「询价整理工作坊」写三版邀请标题，项目名用 workshop。分别突出客户问题、现场演示和交付物。按 A/B/C 展示，等我选。

> 以 B 为底稿，把 A 里那句提问放到最前面。删掉“效率翻倍”，再给我两版。

> 第二版定稿。以后这个项目发给销售负责人的邀请都先说现场要解决的事，别用空泛的承诺。只记在这个项目里。

1. Agent 用自己的创作工具产出候选并提交。图片可以合成带字母的对比图，文字可直接比稿。
2. 每次选择都关联到当时的作品。组合不同方案会开启新一轮，保留原图、批注和父稿关系。
3. 最后一句可以形成一条待确认规则。人确认后，下次相同场景才会召回。单独一句“选 B”不会修改长期偏好。
4. 在另一个使用同一库的 Agent 里试试“用 TasteQuay 继续 workshop 上次的改稿，先告诉我保留了什么”。不需要粘贴原聊天记录。

也可说“把这张图存为 workshop 的参考，只借鉴上半部的标题层级，备注配色不适用”。参考资料可带来源、标签、局部区域、行号或时间段。素材授权与生成能力由用户和宿主提供。

## 每次只读和当前任务有关的内容

默认只注册三个工具。日常调用不用把完整文档、历史选择和素材库塞进上下文。

| 工具 | 首次拿到什么 | 什么时候继续 |
| --- | --- | --- |
| `taste_recall` | 当前项目和作品类型下的规则与参考摘要，默认合计最多 4 条、1,536 字节 | 需要理由、有例外或摘要不全时，按 ID 打开 |
| `taste_open` | 一条记录的摘要 | 指定字段、分页读正文或显式请求一次 `preview` |
| `taste_action` | 只传 `op` 时得到该操作的用法 | 带上 `args` 才执行，例如提交候选或记录反馈 |

默认模式单次工具结果的 JSON 正文上限为 2,048 个 UTF-8 字节。图片单独返回，重复请求可以带上 `if_unchanged`。这个上限只约束工具返回的文字，不能限制宿主的整个对话或图片消耗。[渐进式披露与接口示例](docs/protocol.md)

## 本地演示

这个示例只用自带素材，会在一个新的临时目录生成一轮待评审的海报和对比图。不会写入正式库或替你选择。

```powershell
$demo = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$review = .\tastequay.exe --home $demo demo | ConvertFrom-Json
.\tastequay.exe --home $demo export $review.review_id (Join-Path $demo 'comparison.jpg')
```

## 数据和适用范围

- 数据保存在本机 SQLite 中，可离线搜索、备份和恢复。多个受信任客户端可在同一台机器共用一个库。不同客户的保密数据请使用不同的库和系统权限。项目名只用于筛选。
- 传给宿主的文字与预览受宿主的数据政策和模型配置影响。请先脱敏。TasteQuay 不会自动抓取外链、训练模型、自动发布作品或获取其他会话。
- 支持文字与图片比稿。音视频可保存原件并做时间标注，播放或转码需借助宿主。大文件建议留在原处，存放摘要与可用片段。

[架构和边界](docs/architecture.md) · [接口](docs/protocol.md) · [运维](docs/operations.md) · [验证方法和结果](docs/verification.md) · [MIT © 2026 kirie123](LICENSE)
