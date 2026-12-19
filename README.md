# Lean 4 证明研究台

独立 Rust 库，提取自 [ProofMesh 828074bf](https://github.com/ProofMesh-org/ProofMesh/tree/828074bfe5dc8951fca03d5e4c856519ac3d8d5d/rust/crates)。保留原始 MIT 许可。skeleton 源自 pm-service 的 MCP 模块，assembly 与 ChildNodeSpec 源自 pm-domain，错误类型已本地化。

- `skeleton::expand_skeleton` 将带孔的草稿拆成子任务和胶水文本。
- `assembly::assemblable_set` 检查子树、共享依赖与可拼装条件。

```sh
cargo test --locked
```

测试可脱离 Lean 工具链运行。只有受控验证流程可以产生编译、公理检查和合并证据。本库不会提交证明、创建租约或改变 PM 状态。

## 研究台契约草案

`bench.json` 声明能力，`examples/request.json` 是合成请求，摘要取研究台 ID 的 UTF-8 字节。将请求交给 [Verifier](https://github.com/ProofMesh-org/ProofMesh-Verifier) 离线检查时只应收到未执行状态。清单不会自动注册或授权。

## 协作

使用 Rust 1.88+，建议在 Linux 运行。参见[主仓架构提案](https://github.com/ProofMesh-org/ProofMesh/issues/885)和[本仓首期任务](https://github.com/ProofMesh-org/ProofMesh-Bench-Lean4/issues/1)。开发变更请基于 `dev`，稳定基线保留在 `main`。

## 从已接受的 PM 报告规划候选

`lean-plan` 从标准输入读取一份 JSON（最多 2 MiB）。成功时标准输出是可直接交给 PM 的交付请求。失败时只向标准错误说明问题并以状态 1 退出。

```sh
cargo build --locked --bin lean-plan
target/debug/lean-plan < examples/plan.json | jq '.content | fromjson'
jq '.kind="leaf_proof" | .body="by decide" | .request_id="leaf1"' examples/plan.json \
  | target/debug/lean-plan | jq '.content | fromjson'
```

样例使用 ProofMesh `c2bb59d` 的 `bench-725-report.json` 正文和合成的 PM 字段。样本间距仅用于演示，报告的负结果与未解决的数学缺口仍然保留。

1. 调用方用原成员身份从 `/api/v4/projects/{p}` 取得 `POST /work/{w}/claim` 的回执，作为 `lease`。读取同轮 `GET /work/{w}` 作为 `work`，也可用紧邻本次认领的 OPEN 快照。必须有规划者明确提供的 `spec`，包含有序导入数组 `imports`、命题字符串 `statement` 和共享前置字符串数组 `assumptions`。没有假设时显式传空数组。
2. 按 `work.source.delivery_id` 在同一项目请求 `GET /deliveries/{id}`，将完整响应作为 `delivery`。本进程不联网，无法证明响应的出处。调用方须从 PM 实际回查，禁止使用提交回执或“最新交付”代替。入口核对锁定的清单、项目、工作、版本、复核者、接受状态、证据声明和正文摘要。原文按 UTF-8 计算，保留末尾换行。
3. 附加 `kind`、`body` 和 `request_id`。叶子候选使用 `leaf_proof` 与显式证明项。拆解候选使用 `decomposition` 与带命名孔的骨架。所有子目标继承同一份冻结前置，初始为 OPEN。报告只供参考，任何候选都需要后续独立检查。
4. 调用方保存输出并提交到同一项目的 `POST /work/{w}/deliveries`。PM 负责检查实际持租人和过期时间并执行幂等写入。重试须原样重放相同请求。两种示例分别在独立流程中试用，一次认领只能交付一次。这里只输出 `proposal`，不创建子工作，不对编译、证明或证书作结论。

`config_sha256` 对按 `imports`、`statement`、`assumptions` 顺序紧凑序列化的 JSON 计算。数组顺序保留。`input_fingerprint` 为 `sha256:` 加原交付正文摘要。`content` 是 UTF-8 JSON 字符串，最多 64 KiB。`plan_sha256` 对移除该字段后、按对象键排序的紧凑 JSON 计算，涵盖项目、目标工作及版本、来源、冻结输入和候选文本。三个摘要都使用 SHA-256，小写十六进制，不另加换行。

`lean-plan` 会检查叶子和展开后的胶水中是否残留独立的 `sorry` 或 `admit`。它会跳过注释、普通字符串、原始字符串、字符和带引号的标识符。插值字符串可能包含表达式，暂不支持。此检查无法判断战术产生的子目标是否全部解决，仍需交给 Lean 检查。

子目标按出现顺序命名为 `goal_1`、`goal_2` 等。若实际生成的名称已在骨架、命题、假设或导入路径中作为标识符出现，入口会指出冲突名称并停止规划。注释与字符串中的同名文本不影响规划。

## 多层装配和重规划

单个、已选定的快照可直接使用 `assemblable_set`。如果允许重规划，在选定各节点的证明体或胶水后，改用 `assemblable_for_plan(nodes, current, &body_revisions)`。规划者持久化单调递增的 `generation` 和草案的 `plan_sha256`。即使退回相同文本也应递增代次。调用方记录每份结果生成时的两个值，不得在读取旧结果时改写为当前版本。

必要子项 OPEN、缺少胶水、来源版本不符都会阻塞依赖它的父节点。缺边、重复节点、重复依赖或环会让整个快照失效。可拼装集合只用于规划下一步，不授权写回，也不证明根节点正确。
