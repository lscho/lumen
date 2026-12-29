# 快速开始

**前置条件**：Rust ≥ 1.89；依赖已缓存时可完全离线构建，首次构建需联网拉取 crates 或使用本地缓存。

```bash
# 日常体验与性能验证推荐 release 构建
cargo run --release --offline

# 开发构建（含调试符号，交互和画布渲染偏慢）
cargo run --offline

# macOS 也可以直接打开已打包的应用
open target/Lumen.app

# 排查 CPUI 不必要的重绘
CPUI_TRACE=1 cargo run --release --offline
```

首次使用：点击右上角设置（或 `⌘,`）→「接口」新增接口，填写名称、模型、地址、协议与支持的粒度 → 设为默认并设置 API Key →「测试连接」→ 回到工作台按 `⌘ + Enter`（Windows `Ctrl + Enter`）生成。

相关：[技术栈与目录结构](stack-and-layout.md) · [开发校验](verification.md) · [生成工作台](../features/studio.md)

返回：[文档索引](../README.md)
