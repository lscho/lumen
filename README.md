# Lumen · AI 生图工作台

基于 CPUI 的深色专业 AI 生图桌面客户端原型，面向 macOS 与 Windows。首版界面覆盖独立生成工作台、无限画布、生成记录、提示词库和居中设置弹窗。

## 功能概览

- 文生图、图生图与批量生成入口
- GPT Image、Gemini、Grok Imagine 模型选择
- Sub2API 等 OpenAI 兼容中转站配置
- 官方 OpenAI、Gemini 原生和 xAI 通道配置入口
- 四图结果网格、结果选中和放入画布
- 无限画布点阵背景、工具栏、缩放、节点编辑、分组折叠与项目导出
- 画布节点直接渲染本地资源，支持以选中节点执行变体、扩展画面和重绘
- 本地 SQLite 批次记录、画布场景与图片资产目录
- JSON 状态保存，提示词模板支持变量、收藏和参数预设
- OpenAI Images 兼容生成与编辑、Gemini 原生 `generateContent`、异步连接测试
- macOS Keychain 与 Windows Credential Manager 密钥保存
- Lumen macOS 风格应用图标，窗口、侧边栏和安装包使用同一套 logo
- 生成记录搜索入口和提示词库分类入口
- 资产顺序写入本地状态，重启后画布继续使用原节点资源

## 构建

离线构建需要本机已经缓存 CPUI 及其依赖。

```bash
cargo check --offline
cargo build --offline
```

## 本地开发启动

在项目目录执行下面的命令即可启动开发版窗口。

```bash
cd /Users/lscho/www/ai-image-generator
cargo run --offline
```

开发版包含调试符号，交互和画布渲染会明显慢于正式构建。日常体验和性能验证建议使用优化构建。

```bash
cargo run --release --offline
```

macOS 也可以直接打开已打包的应用。

```bash
open target/Lumen.app
```

需要观察 CPUI 是否产生了不必要的重绘时，可以临时开启跟踪日志。

```bash
CPUI_TRACE=1 cargo run --release --offline
```

macOS 应用包位于 `target/Lumen.app`。应用资料默认保存到 `~/Library/Application Support/ai-image-workbench`。Windows 使用 `%APPDATA%\\ai-image-workbench`。

## GitHub 构建与发布

`.github/workflows/build.yml` 会在主分支推送、Pull Request 和手动运行时执行格式检查、测试、Clippy 和四个平台构建。构建矩阵包含 macOS arm64、macOS Intel、Windows x64 和 Linux x64。

推送 `v*` 标签时，工作流会把 macOS ZIP/DMG、Windows ZIP 和 Linux tar.gz 自动发布到 GitHub Release。macOS 包会生成 `Lumen.icns`、创建 `.app`、执行签名校验并生成 DMG。正式 Developer ID 签名可以在仓库环境中通过 `SIGN_IDENTITY` 扩展脚本接入。

本地生成 macOS 安装包可以运行：

```bash
cargo build --release --locked --target aarch64-apple-darwin
bash scripts/package_macos.sh aarch64-apple-darwin
```

logo 源文件位于 `assets/lumen-logo.png`，macOS 图标由 `scripts/package_macos.sh` 使用 `sips` 和 `iconutil` 生成。

## 设计稿

设计稿与设计规范位于 `design` 目录。

- [设计规范](design/DESIGN_SPEC.md)
- [设计交付说明](design/DESIGN_HANDOFF.md)
- [生成工作台 PNG](design/screens/01-studio-dark.png)
- [无限画布 PNG](design/screens/02-canvas-dark.png)
- [生成记录 PNG](design/screens/03-history-dark.png)
- [提示词库 PNG](design/screens/04-prompts-dark.png)
- [设置弹窗 PNG](design/screens/05-settings-dark.png)

重新生成静态设计稿可以运行 `python3 design/generate_designs.py`。

## 项目文件格式

从画布导出的项目保存在应用资料目录的 `exports/lumen-project-时间戳` 目录中。目录包含 `project.json` 清单和 `assets` 相对资源目录。清单保存当前生成参数、画布节点、缩放与平移状态，导入时会把资源复制回本地资料库。项目包不包含任何 API Key。

旧版单文件 JSON 项目仍可导入。它缺少画布场景时会使用默认场景。

## 验证状态

本地已通过以下检查。

```bash
cargo check --offline
cargo test --offline
cargo clippy --offline -- -D warnings
```

设计规范已经定义三类通道的协议边界和蒙版能力策略。实际通道的可用模型、编辑能力和响应格式仍以服务商接口为准。
