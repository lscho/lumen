# Lumen

![Rust](https://img.shields.io/badge/Rust-1.89%2B-000000?style=flat-square&logo=rust&logoColor=white)
![CPUI](https://img.shields.io/badge/CPUI-0.2.0-A99BFF?style=flat-square)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-2C2D35?style=flat-square)
![Local First](https://img.shields.io/badge/local--first-64D5A2?style=flat-square)
![License](https://img.shields.io/badge/license-Apache--2.0-6CA6FF?style=flat-square)

**本地优先的 AI 生图工作台** —— 纯 CPU 渲染、原生系统窗口、无限画布、多通道兼容、智能分层。

Lumen 是一款用 Rust 与 CPUI 构建的桌面端 AI 生图客户端：工作台生成、无限画布二次创作、智能分层拆图、本地 SQLite 记录与提示词库全部留在用户本机，API Key 仅存于系统凭据库，导出的项目包不含密钥。

## 项目概览

- **纯 CPU 即时模式 UI**：无 WebView、无 Electron、无 GPU 依赖，CPUI 0.2.0 直接绘制，依赖精简。
- **真正的原生多窗口**：设置、重绘、模板、项目、删除确认全部使用操作系统原生独立窗口，支持多层弹窗共存，不画遮罩或假红绿灯。
- **深色 / 浅色双主题视觉体系**：统一设计令牌与语义色，默认深色专业工作台，支持浅色与跟随系统外观。
- **本地优先与密钥隔离**：SQLite 存批次、JSON 存状态、本地目录存图片；密钥仅交给系统凭据库。
- **多协议通道抽象**：OpenAI Images 兼容、Gemini 原生 `generateContent`、Grok Imagine 与各类中转站统一接入，通道能力显式声明。
- **智能分层（特色功能）**：面向 Gemini 原生 Nano Banana 3 的一键图层拆解——AI 补全被遮挡背景并拆出独立透明素材层，左右分栏对比原图与结果，支持滚轮缩放、拖动调整图层位置，并可本地导出分层 PSD、对齐 PNG 或叠放到无限画布。

## 特色功能：智能分层

「智能分层」是 Lumen 内置的图层拆解工作流：用一张普通图片，通过 Gemini 原生协议的 Nano Banana 3（`gemini-nano-banana-3`）一次拆出 AI 补全遮挡后的不透明背景（Layer 0）与若干透明 RGBA 前景素材，再在本地合成为可继续编辑、可导出的分层文件。

- **上传即用**：顶栏独立「智能分层」页；未选图时整块区域提示上传，支持点击上传、拖入 PNG / JPG / WebP，或一键使用「画布当前图」「工作台结果」。
- **AI 拆层 + 单层细拆**：自动按 z-order 拆出独立素材与文字层并补全被遮挡背景，可指定目标层数与重点素材清单；混在一起的图层可继续「细拆」（最多 3 级，支持撤销还原）。
- **左右分栏对比与手动校正**：分层成功后左侧原图、右侧分层结果；中间分割线可拖动调整两栏宽度，两侧各自支持鼠标滚轮缩放、拖拽平移与重置视图；右侧预览里可直接按住任意图层拖动微调位置，松手即写回图层像素。
- **图层栈与本地导出**：显隐开关、中文图层改名、「单层」隔离预览；本地纯 Rust 导出分层 PSD（PackBits RLE + 合并预览图）、导出对齐 PNG 文件夹，或把可见图层按原坐标叠放到无限画布（支持 `⌘Z` 撤销）。拆层与导出均在后台线程执行，切页不中断。
- **任务自动保存与历史回看**：每次拆层结果自动保存到独立保存目录（`设置 › 通用 › 智能分层保存位置`，默认 `下载目录/Lumen 智能分层`），右侧「任务记录」列出缩略图、原图名、尺寸与图层数；点击任一任务即可重新载入上次的原图与分层结果，后续编辑会回写同一任务。

详见 [生成工作台与智能分层](docs/features/studio.md#智能分层)。

## 文档

完整导航见 [docs/README.md](docs/README.md)。
- **功能特性**：[生成工作台与智能分层](docs/features/studio.md) · [无限画布与项目](docs/features/canvas.md) · [生成记录与提示词库](docs/features/history-and-prompts.md) · [本地数据与隐私](docs/features/local-data.md)
- **设计特色**：[原生窗口与窗口生命周期](docs/design/native-windows.md) · [视觉令牌（深色 / 浅色）](docs/design/visual-tokens.md) · [通道能力显式声明](docs/design/channel-capabilities.md) · [可移植的自包含项目格式](docs/design/project-format.md)
- **快速上手**：[技术栈与目录结构](docs/getting-started/stack-and-layout.md) · [快速开始](docs/getting-started/quick-start.md) · [开发校验](docs/getting-started/verification.md)
- **应用内更新**：[更新机制](docs/updates/in-app-update.md) · [签名密钥](docs/updates/signing-key.md)
- **构建与发布**：[CI 与 Release 资产](docs/release/ci-and-assets.md) · [Apple 签名公证](docs/release/apple-signing.md) · [发版步骤](docs/release/release-steps.md) · [本地打包](docs/release/local-packaging.md)
- **其他**：[后续方向](docs/overview/roadmap.md) · [贡献指南](docs/contributing.md) · [开发规范与 CPUI 版本红线](AGENTS.md)

## 许可证

本项目采用 [Apache License 2.0](LICENSE) 开源。
