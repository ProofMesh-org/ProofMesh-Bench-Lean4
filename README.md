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
