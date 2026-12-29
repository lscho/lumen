# 技术栈与目录结构

- **Rust 2024**（MSRV 1.89）· **CPUI 0.2.0**（纯 CPU 即时模式 UI）· `rusqlite`（bundled）· `serde` / `serde_json` · `ureq 3.3`（rustls）· `ed25519-dalek`（更新验签）· `roxmltree`（更新源解析）· `sha2` · `chrono` · `uuid` · `base64`

```text
.
├── src/
│   ├── main.rs              # 应用状态、界面与交互、无限画布、SQLite 与本地存储
│   ├── updates.rs           # 自动更新核心：检查调度、Ed25519 验签、下载与退出后安装
│   ├── updates/             # macOS / Windows / Linux 平台安装实现与 PowerShell 更新脚本
│   └── api.rs               # OpenAI Images 兼容 / Gemini 原生请求与响应解析
├── docs/                    # 当前项目文档（见 docs/README.md）
│   └── cpui/                # CPUI 0.2.0 本地离线缓存，不纳入 git
├── scripts/                 # 打包、签名、图标生成与文档同步脚本
├── assets/                  # 应用图标与示例图片
├── AGENTS.md                # 开发约束与 CPUI 版本红线
├── LICENSE                  # Apache License 2.0
└── .github/workflows/       # CI 检查与多平台 Release 构建
```

返回：[文档索引](../README.md)
