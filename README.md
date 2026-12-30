# Lumen

![Rust](https://img.shields.io/badge/Rust-1.89%2B-000000?style=flat-square&logo=rust&logoColor=white)
![CPUI](https://img.shields.io/badge/CPUI-0.2.0-A99BFF?style=flat-square)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-2C2D35?style=flat-square)
![Local First](https://img.shields.io/badge/local--first-64D5A2?style=flat-square)
![License](https://img.shields.io/badge/license-Apache--2.0-6CA6FF?style=flat-square)

**本地优先的 AI 生图工作台** —— 纯 CPU 渲染、原生系统窗口、无限画布、多通道兼容。

Lumen 是一款用 Rust 与 CPUI 构建的桌面端 AI 生图客户端：工作台生成、无限画布二次创作、本地 SQLite 记录与提示词库全部留在用户本机，API Key 仅存于系统凭据库，导出的项目包不含密钥。

## 项目概览

- **纯 CPU 即时模式 UI**：无 WebView、无 Electron、无 GPU 依赖，CPUI 0.2.0 直接绘制，依赖精简。
- **真正的原生多窗口**：设置、重绘、模板、项目、删除确认全部使用操作系统原生独立窗口，支持多层弹窗共存，不画遮罩或假红绿灯。
- **深色专业视觉体系**：统一设计令牌与语义色，代码与视觉风格保持一致。
- **本地优先与密钥隔离**：SQLite 存批次、JSON 存状态、本地目录存图片；密钥仅交给系统凭据库。
- **多协议通道抽象**：OpenAI Images 兼容、Gemini 原生 `generateContent`、Grok Imagine 与各类中转站统一接入，通道能力显式声明。

## 文档

完整导航见 [docs/README.md](docs/README.md)。
- **功能特性**：[生成工作台](docs/features/studio.md) · [无限画布与项目](docs/features/canvas.md) · [生成记录与提示词库](docs/features/history-and-prompts.md) · [本地数据与隐私](docs/features/local-data.md)
- **设计特色**：[原生窗口与窗口生命周期](docs/design/native-windows.md) · [深色视觉令牌](docs/design/visual-tokens.md) · [通道能力显式声明](docs/design/channel-capabilities.md) · [可移植的自包含项目格式](docs/design/project-format.md)
- **快速上手**：[技术栈与目录结构](docs/getting-started/stack-and-layout.md) · [快速开始](docs/getting-started/quick-start.md) · [开发校验](docs/getting-started/verification.md)
- **应用内更新**：[更新机制](docs/updates/in-app-update.md) · [签名密钥](docs/updates/signing-key.md)
- **构建与发布**：[CI 与 Release 资产](docs/release/ci-and-assets.md) · [Apple 签名公证](docs/release/apple-signing.md) · [发版步骤](docs/release/release-steps.md) · [本地打包](docs/release/local-packaging.md)
- **其他**：[后续方向](docs/overview/roadmap.md) · [贡献指南](docs/contributing.md) · [开发规范与 CPUI 版本红线](AGENTS.md)

## 许可证

本项目采用 [Apache License 2.0](LICENSE) 开源。
