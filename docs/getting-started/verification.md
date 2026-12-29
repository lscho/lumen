# 开发校验

提交前请对齐 CI 的四项检查（零 `fmt` 差异、零 Clippy 警告）：

```bash
cargo fmt --all -- --check
cargo check --offline --locked
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
```

> 项目锁定 `cpui = 0.2.0`，API 与新版文档存在差异。编写 UI 代码前请先查阅本地缓存的 `docs/cpui/API_INDEX.md` 与 [AGENTS.md](../../AGENTS.md)，不要照搬 0.4.x 文档。本地缓存不纳入 git，可通过 `python3 scripts/sync_cpui_docs.py` 重新生成。

相关：[CI 流程与发布资产](../release/ci-and-assets.md) · [贡献指南](../contributing.md)

返回：[文档索引](../README.md)
