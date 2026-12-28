# 给 Agent 的接口

默认入口是 `tastequay mcp`。宿主通过标准输入输出交换逐行 JSON-RPC。随附的 [Skill](../plugins/tastequay/skills/tastequay/SKILL.md) 只放常用步骤，[操作示例](../plugins/tastequay/skills/tastequay/references/workflow.md) 按需阅读。普通编程任务不需要查询品味库。

日常创作默认只读，按用户要求的数量交付。两张图标、三道采访题都可以是一份任务的多个成品。只有明确要求比较、选稿，或继续已有评审时才进入评审流程。查历史只读已有记录。[项目反馈记录](feedback.md)必须先获授权。一次修改不会改变正式规则，有明确的长期记忆请求才发起偏好提案。

## 控制上下文

| 时机 | 调用 | 返回 |
| --- | --- | --- |
| 准备创作 | `taste_recall` | 相关规则、参考的短摘要和 ID |
| 继续上次的评审 | `taste_action` → `session_manage` 按项目 `list`，再 `taste_open` | 一页任务、一个任务的当前轮次和评审 ID |
| 记不清某个操作 | `taste_action({"op":"review_record"})` | 仅该操作的参数说明，省略 `args` 不执行 |
| 某条规则有例外 | `taste_open({"id":"pref_…","part":"exceptions"})` | 一条规则的例外 |
| 需要给人看作品 | `taste_open({"id":"rev_…","part":"preview"})` | 固定的标签和一张对比图，文字稿返回短摘录 |
| 多轮修改 | 打开上一轮 `result` 或当前任务 `previous_result` | 对应的用户反馈和保留项 |

**控制的是每次返回量。** 默认工具的第一个 `content` 项为 JSON 文本，按 UTF-8 编码后至多 2,048 字节。没有第二份相同的 `structuredContent`。这一上限不包含请求、工具定义、JSON-RPC 封装、宿主提示、原生确认表单和图片，也无法清理宿主已经保留的消息。不要在每轮聊天中重读资料或轮询评审。已取得足够信息时就停止。

### 1. 取摘要

```json
{
  "project": "workshop",
  "artifact_type": "poster",
  "channel": "社交媒体",
  "audience": "销售负责人",
  "task": "询价 演示",
  "skip_aspects": ["配色"],
  "limit": 4,
  "byte_budget": 1536
}
```

这次用户明确要求了配色，因此跳过旧配色规则。项目为空时只查个人范围。带项目名会同时考虑项目和个人范围。作品类型必填，可明确使用 `web/*` 表示 `web/home` 等直接子类型。受众和渠道要与保存时的名字一致。使用稳定、简短的键。活动名、任务标题放在 `task`，不要拼进项目名。

`taste_list` 用来定位记录。给出精确项目名和 `state="confirmed"` 后，列表仍可能包含不符合当前受众或渠道的规则。摘要列出 `audience` 和 `channel`，空字符串表示该项不限。`scope_partial=true` 表示范围字段未完整显示，可按 ID 打开 `detail` 或单个字段。除非用户要求查看全库，偏好列表和任务列表都应指定项目。省略项目会查全库，不能作为跨项目的回退策略。

例如，项目里用 `poster` 保存海报规则，按“海报”检索可能查空。仅在确信类型同义时，用同项目列表确认名称，再以 `poster` 重试一次 `taste_recall`。保留原来的项目、受众、渠道、任务与排除项。只应用正式召回命中的规则。

- `limit` 合计 1–12 条，默认 4 条。`byte_budget` 是序列化结果的字节预算，范围 512–2,048，默认 1,536。模型的实际分词由宿主决定。
- `partial` 表示该条摘要不全。应用前打开 `rule` 或 `detail`。`has_exceptions` 表示还要读 `exceptions`。`check_overlap` 表示同一层级有多条同维度偏好，先核对再采用。它属于本次检索，单条详情无法还原。即使缩成最小引用，仍保留 ID、极性、`partial` 和已触发的两类提示。只拿到一条时，可保留筛选条件提高预算或条数再查。未能消除歧义时，跳过该维度或请用户判断。
- `truncated` 表示还有条目或信息未返回。要查更多时缩小任务范围，或按项目列出规则、搜索素材。没有必要自动取全。
- 保存本次结果的 `etag`。对同一查询、同一字段或同一页重试时，可把它放入 `if_unchanged`。如果内容相同，只返回 `{"unchanged":true,"etag":"…"}`。换会话后若没有原结果，直接请求摘要。标签只对应这份返回内容，不能判断整个库是否有变化。

### 2. 按 ID 读取

`taste_open` 的参数为 `id`、可选的 `part`、`offset` 和 `if_unchanged`。默认 `part=summary`。`detail` 打开该记录的元数据，正文与预览需要单独请求。

| ID 前缀 | 内容 | 常用 part |
| --- | --- | --- |
| `pref_` | 偏好 | `rule`、`reason`、`exceptions`、`review_id` |
| `ref_` | 参考 | `notes`、`tags`、`annotations`、`source`、`text`、`preview` |
| `ses_` | 任务 | `goal`、`brief`、`previous_result`、`candidates` |
| `rev_` | 本轮评审 | `question`、`labels`、`cards`、`result`、`preview` |
| `can_` | 单份候选 | `lineage`、`design_intent`、`text`、`preview` |
| `sha256_` | 文件内容 | `detail`、`text`、`preview` |

短字段若为数组或标量，值在 `value` 中。长字段分为 `chunk`，返回 `encoding`、`offset` 和可选 `next`。把 `next` 原样作为同一 ID、同一 part 的下次 `offset`。偏移按 Unicode 标量计算。拼接所有分片后，`encoding=json` 再解析一次，`encoding=text` 直接使用。列表则把 `next_offset` 用作下一页的 `args.offset`。分页期间若有并发编辑，请重新读最新摘要。

### 3. 比稿、选择和改稿

以下均为 `taste_action` 的参数。把占位 ID 替换为实际返回值。确认用户需要选稿后再创建任务，已有任务沿用当前轮次。`constraints` 为一个字符串，多条要求可在字符串内换行。

```json
{"op":"session_manage","args":{"action":"create","project":"workshop","artifact_type":"poster","title":"询价整理","goal":"邀请带样例试用","audience":"销售负责人","channel":"社交媒体","constraints":"不承诺未经验证的数字"}}
```

`{"op":"session_manage","args":{"action":"info"}}` 给出程序路径、库目录和导入目录。将获准的候选放在导入目录下，再逐个提交。上传素材每次在 `text`、`path`、`asset_id`、`base64` 中选一个。图片优先用相对路径，复用已存文件优先用 ID。

```json
{"op":"candidate_submit","args":{"session_id":"ses_…","round":1,"title":"单据核对","artifact":{"path":"draft-1.png"}}}
```

提交候选和发起评审都必须传当前正整数 `round`。候选回执的 `revision` 是事务内读到的会话版本。新建任务为 1，每增加一份候选就递增 1。重复提交同一份候选只返回已有记录及当时的会话版本。

提交完毕后，把最后一次提交的 `revision` 传给 `review_request`。下面示例假设第 1 轮提交了两份新候选。多人协作、重试或遇到 `conflict` 时，先 `taste_open` 任务 ID 核对轮次、版本和候选集合，再决定是否冻结。不要去掉版本检查强行重试。

```json
{"op":"review_request","args":{"session_id":"ses_…","round":1,"revision":3,"blind":true,"question":"哪一张让你愿意带一份询价单来试？"}}
```

用返回的 `review_id` 通过 `taste_open` 请求 `preview`。按返回的真实排列展示作品，**等待用户作答**。不要用候选创建顺序猜测 A 或 B。若用户说“用 B 的版式，保留 A 的配色”，可记录为下列内容。

```json
{
  "op": "review_record",
  "args": {
    "review_id": "rev_…",
    "user_reply": "用 B 的版式，保留 A 的配色",
    "decision": "revise",
    "base_candidate": "B",
    "preserve": [{"candidate_id":"A","mark":{"aspect":"配色","note":"保留米色与橙红"}}]
  }
}
```

- `revise` 需要 `feedback` 或保留项，开启下一轮。用 `taste_open` 按任务 ID 查看当前轮次。新稿的 `parents` 填上一轮实际候选 ID，字母只在原评审的反馈中有意义。
- `select` 需要明确的最终 `base_candidate`，锁定任务。跨稿组合用 `revise`。
- `reject_all` 不带底稿和保留项，保留历史并开启下一轮。反馈只用于当前任务。

### 4. 读取参考、添加批注与保存偏好

查找参考用 `reference_manage` 的 `search`，显式传项目名。精简模式的 `get` 返回摘要和批注数量。读取已有批注和预览分别调用 `taste_open`。

```json
{"id":"ref_…","part":"annotations"}
```

```json
{"id":"ref_…","part":"preview"}
```

用户要求存入参考或新增批注时，使用以下 `taste_action` 调用。写批注需要 `mark`，其中必须有 `aspect` 和 `note`。

```json
{"op":"reference_manage","args":{"action":"add","project":"workshop","artifact_type":"poster","title":"示范表格","source":"已授权样例","tags":["询价","单据"],"artifact":{"asset_id":"sha256_…"}}}
```

```json
{"op":"reference_manage","args":{"action":"annotate","reference_id":"ref_…","mark":{"aspect":"标题层级","note":"主标题只占上四分之一","region":[0,0,1,0.25]}}}
```

`mark` 可选一种位置。图像用左上角归一化 `region=[x,y,w,h]`，文本用从 1 起算的闭区间 `lines=[first,last]`，音视频用 `time_ms=[start,end]`。参考的 `search` 使用 `query` 匹配标题、标签、备注和批注。删除参考需显式删除能力。

```json
{"op":"taste_learn","args":{"project":"workshop","artifact_type":"poster","aspect":"开头","polarity":"prefer","rule":"用客户遇到的具体问题开头","reason":"让销售负责人一眼看出现场能解决什么","exceptions":"已有固定标题的联合活动","audience":"销售负责人","review_id":"rev_…"}}
```

偏好提案必须明确指定项目。可选的 `exceptions` 为一个字符串。`project=""` 表示个人范围，`artifact_type="*"` 表示跨作品类型。`polarity` 可选 `prefer` 或 `avoid`。如附上证据，评审需已有结果。列出待确认项可使用 `{"op":"taste_list","args":{"state":"proposed","project":"workshop"}}`。

`taste_confirm` 和 `taste_forget` 各接收一个 `preference_id`。核对完整规则、范围和例外后再请求用户确认。默认通过原生表单完成。没有表单时保留提案，交给本人[在命令行确认](operations.md)。Agent 不得自行执行所有者命令。

## 其他入口

- CLI 精简模式与默认 MCP 使用同一套参数。例如 `echo '{"artifact_type":"poster"}' | tastequay call --compact taste_recall -`。图片不会以 base64 打印到终端，改用 `export`。
- `tastequay tools --compact` 输出默认工具定义。需要完整 JSON Schema 的集成方可用 `tastequay tools`、`tastequay mcp --full-tools` 或 `tastequay call <操作名> <JSON|@文件|->`。该模式有 13 个直接工具，评审用 `review_get`，单图用 `reference_manage` 的 `preview`，没有默认模式的统一文本上限。
- 遇到 `conflict` 先重新读取当前轮次，`busy` 短暂等待后再核对状态，`forbidden` 不要通过切换入口绕过。传输中断时，先检查提交是否已生效。
