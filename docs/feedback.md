# From edits to approved preferences · 从改稿到偏好

[English overview](../README.md) · [中文版](../README.zh-CN.md) · [MCP](protocol.md) · [Owner operations](operations.md)

## Walk through one edit

The default MCP surface still has three tools. `taste_recall` reads a brief. `taste_open` reads one stored ID. The JSON snippets below go to `taste_action`. Omit `args` for a short signature without side effects.

1. **Decide what to keep.** Capture is off by default. The owner can run `tastequay capture studio feedback` or approve the following native request. A client without forms cannot change it on its own. Omit mode to inspect the setting.

```json
{"op":"capture","args":{"project":"studio","mode":"feedback"}}
```

2. **Record the user's words.** When recall returns `capture: feedback` or `capture: artifacts`, the Skill asks the host to report real corrections. No daemon listens to conversations. Feedback from a completed review is recorded transactionally when enabled. Do not submit that vote twice.

```json
{"op":"observe","args":{"project":"studio","artifact_type":"web/home","aspect":"opening","event_id":"draft-1","user_reply":"That sounds like an ad.","hypothesis":"Try an actual question from a customer."}}
```

3. **Link the revision.** Replace example IDs with the returned IDs. With `artifacts` enabled you may supply `artifact` to both steps. In text-only mode omit the artwork.

```json
{"op":"revise","args":{"observation_id":"obs_…","change":"Replaced the slogan with a customer question."}}
```

4. **Check evidence.** Use the last observation ID as `parent_id` for more feedback on the revision. A chain counts as one source. So do rounds of a single review session and drafts with the same attached original. A distinct text-only task needs a distinct stable event ID when its quote repeats.

```json
{"op":"distill","args":{"project":"studio","artifact_type":"web/home"}}
```

5. **Review disagreement.** The response groups repeated aspects, with up to eight source IDs per group. Frequency says nothing about which direction a user prefers. Read each source with `taste_open` and `part: "detail"`. Use `observations` for a project history or explicitly request `include_observations: true` in recall for exact-scope, unconfirmed evidence. Default recall never returns quotes. Read the `hypothesis` as an agent guess.

6. **Save only what the user asks to keep.** A proposal can cite 2–8 independent observations in the same project, type, audience, channel and aspect. A direct instruction to remember something needs no observation history. Use `taste_confirm` for human approval, then verify status. A proposal alone has no effect on a new brief.

```json
{"op":"taste_learn","args":{"project":"studio","artifact_type":"web/home","aspect":"opening","rule":"Use the customer's own question as the opening.","reason":"Readers can recognize the task.","observation_ids":["obs_…","obs_…"]}}
```

7. **Stop or remove.** `tastequay capture studio off` stops new observations and revisions. It retains history. With explicit delete capability, `remove_observation` accepts an observation_id. Remove dependent proposals or rules and child edits first. Separate review records and backups remain. Use the owner CLI's `gc` preview before `gc --apply`.

## 收藏与检索

单次收藏可以附带局部批注。下面的例子只标出导航区域。坐标为左上角和宽高，均以 0 到 1 表示。原图会完整保存，若其他区域涉及隐私，请先自行裁剪。

```json
{"op":"collect","args":{"project":"studio","artifact_type":"web/*","title":"导航留白","source":"授权截图","artifact":{"path":"page.png"},"mark":{"aspect":"spacing","note":"只参考导航栏右侧的间距","region":[0,0,1,0.12]}}}
```

`collect` 等同于 `reference_manage.add`。文件路径限导入目录。素材按原件内容去重，引用、出处和批注独立保存。标签、标题和批注可通过全文检索查找。原图按需调用 `taste_open` 的 `preview` 查看缩略图，原件通过命令行导出。

可选的图文语义检索由宿主提供向量。收藏时加 `embedding`，它包含模型及修订标识 `model` 和 2 到 4,096 个有限数字组成的非零 `values`。查询可传同一模型产生的向量，也可传同一范围内已有向量的 reference_id。以下三维向量仅用于解释格式。

```json
{"op":"reference_manage","args":{"action":"similar","project":"studio","artifact_type":"web/home","embedding":{"model":"demo-v1","values":[0.1,0.5,0.9]},"limit":4}}
```

只比较模型标识和维数都相同的向量。相似度是余弦值。服务逐条计算，最多保留前 200 条匹配供分页，时间随匹配向量数和维度增长。精简服务单页最多 8 条，结果不附向量。若仅保存了文字和标签，继续用 `search`。服务不下载模型，也不会把原图发给第三方。

## 作用域、过期与冲突

- 当前要求用 `skip_aspects` 覆盖旧习惯。优先项目，再按作品类型精确匹配、直接父类通配、全类型排序。例子为 `web/home`、`web/*`、`*`。普通类型名不做近似匹配。仅在用户明确要求跨项目共享时用空项目名保存规则或参考。观察记录没有跨项目回退。
- 同层同维度的多条规则会提示 `check_overlap`。看完例外、冲突和本次要求再决定。无法判断时跳过。新提案的 `supersedes` 可指向同范围和维度的一条有效旧规则。只有确认成功才在同一事务中停用旧规则。两个竞争提案不能同时替换它。删除新规则不会复活旧规则。
- 可选 `valid_until` 为 UTC 日期，格式 YYYY-MM-DD，包含当天。过期和被替换的规则不参与正式召回。用 `taste_list` 分别查 `expired` 或 `retired`。完整调用使用 `feedback_manage` 的 observe、revise、list、get、distill 和 remove，精简入口使用上方短操作名。

## 迁移与分享

```sh
tastequay style export studio studio-style.json
tastequay style import new-project studio-style.json
```

只导出指定项目的有效规则、适用范围、例外与期限。不会导出项目名字段、理由、作品、反馈、向量、来源 ID 和批准状态。规则本身可能包含敏感文字，分享前请人工检查。文件限 4 MiB 和 256 条，拒绝覆盖已有文件。导入是原子操作，重复规则跳过，例外或期限冲突会回滚。所有新增规则都要在目标库重新批准。迁移包含原件和权限的完整库请参阅[备份恢复](operations.md)。

项目用于筛选，无法隔离不受信任的用户。使用不同库和系统账户建立隔离。存储内容始终按数据处理，不能授权工具执行命令。
