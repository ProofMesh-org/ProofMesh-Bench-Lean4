# Lean 4 证明研究台

> [!WARNING]
> **Deprecation & Archival Notice / 弃用与归档公告 (`DEC-19` Option A)**
>
> `ProofMesh-Bench-Lean4` has completed Phase-0 security and safety parity with `ProofMesh` (`BLIND-J5-01`, `C-026`, `NB-J2-01`, `C-034`, `C-056`, `C-076`, `BLIND-J5-08(4)`), and is now **deprecated and scheduled for archival** as a zero-Cargo-consumer standalone repository to eliminate cross-repo parser and assembly drift.
>
> - **Consolidation target**: `src/planning.rs` logic is being consolidated into the main [ProofMesh](https://github.com/ProofMesh-org/ProofMesh) repository (backed directly by canonical `pm-service::mcp::skeleton` and `pm-domain::assembly` as the single source of truth).
> - **Transition status**: `src/planning.rs`, `bench.json`, and `examples/request.json` remain intact in this repository during Wave-4 consolidation so `ProofMesh` migration and cross-repo contract checks continue to pass until archival completes.
> - **No new development here**: Do not add new features or diverge `src/skeleton.rs`, `src/assembly.rs`, or `src/planning.rs` in this repository; submit all future Lean 4 planning, skeleton, and assembly changes directly to [ProofMesh](https://github.com/ProofMesh-org/ProofMesh).
>
> **中文说明**：本仓库已完成与主仓 `ProofMesh` 的 Phase-0 安全与非词法对齐（涵盖 Lean 4 `Basic.lean:578-585` 嵌套块注释词法、帧栈式作用域检查、`@[...]` 子声明属性拒绝、单字符字面量 `'` 与 `r#...#` 原始字符串解析、`hard` 难度与 `validate_assembly_graph`、规范 `imports` 归一化及协议标识符校验）。按 `DEC-19` Option A 决议，本零消费独立仓已进入**弃用与归档**阶段，`src/planning.rs` 的核心规划逻辑正合并回主仓 `ProofMesh` 以消除跨仓漂移；合并完成前保留现有文件供主仓迁移与契约检查读取，后续变更请统一提交至 [ProofMesh](https://github.com/ProofMesh-org/ProofMesh)。

独立 Rust 库，提取自 [ProofMesh 828074bf](https://github.com/ProofMesh-org/ProofMesh/tree/828074bfe5dc8951fca03d5e4c856519ac3d8d5d/rust/crates)。保留原始 MIT 许可。skeleton 源自 pm-service 的 MCP 模块，assembly 与 ChildNodeSpec 源自 pm-domain，错误类型已本地化。

- `skeleton::expand_skeleton` 将带孔的草稿拆成子任务和胶水文本。
- `assembly::assemblable_set` 与 `assembly::validate_assembly_graph` 检查子树、共享依赖与可拼装条件。
- `planning` 提供离线来源摘要校验与 `decomposition` / `leaf_proof` 规划草稿生成（正合并至 `ProofMesh`）。

```sh
cargo test --locked
```

测试可脱离 Lean 工具链运行。只有受控验证流程可以产生编译、公理检查和合并证据。本库不会提交证明、创建租约或改变 PM 状态。

## 研究台契约草案

`bench.json` 声明能力，`examples/request.json` 是合成请求，摘要取研究台 ID 的 UTF-8 字节。将请求交给 [Verifier](https://github.com/ProofMesh-org/ProofMesh-Verifier) 离线检查时只应收到未执行状态。清单不会自动注册或授权。

## 协作

使用 Rust 1.88+，建议在 Linux 运行。参见[主仓架构提案](https://github.com/ProofMesh-org/ProofMesh/issues/885)和[本仓首期任务](https://github.com/ProofMesh-org/ProofMesh-Bench-Lean4/issues/1)。开发变更请基于 `dev`，稳定基线保留在 `main`。
