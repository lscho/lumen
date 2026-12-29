# Lumen 项目文档

本目录只保存 Lumen 自身的项目文档，按小节拆分为独立文件；`docs/cpui/` 是 CPUI 0.2.0 的本地离线文档与源码缓存，由 `python3 scripts/sync_cpui_docs.py` 生成，**不纳入 git 索引**。

## 项目概览

| 文档 | 说明 |
| --- | --- |
| [为什么选 Lumen](overview/why-lumen.md) | 纯 CPU UI、原生多窗口、本地优先与多协议通道 |
| [后续方向](overview/roadmap.md) | 平台验证、服务商适配与画布体验演进 |

## 功能特性

| 文档 | 说明 |
| --- | --- |
| [生成工作台](features/studio.md) | 文生图 / 图生图、比例与分辨率、通道接入与 AI 编辑 |
| [无限画布与项目](features/canvas.md) | 点阵画布、图层与撤销重做、自包含项目目录 |
| [生成记录与提示词库](features/history-and-prompts.md) | SQLite 批次筛选与复用、模板分类与多层窗口 |
| [本地数据与隐私](features/local-data.md) | 存储方式、系统凭据库、备份与资料目录 |

## 设计特色

| 文档 | 说明 |
| --- | --- |
| [原生窗口与窗口生命周期](design/native-windows.md) | `dialog_parent`、窗口状态同步与删除二次确认 |
| [深色视觉令牌](design/visual-tokens.md) | 主色板、语义色与可访问性策略 |
| [通道能力显式声明](design/channel-capabilities.md) | 粒度与蒙版能力动态声明、协议映射 |
| [可移植的自包含项目格式](design/project-format.md) | `project.json` + 相对 `assets/` 与旧版兼容 |

## 快速上手

| 文档 | 说明 |
| --- | --- |
| [技术栈与目录结构](getting-started/stack-and-layout.md) | 依赖清单与仓库目录说明 |
| [快速开始](getting-started/quick-start.md) | 构建运行、首次接口配置与生成快捷键 |
| [开发校验](getting-started/verification.md) | `fmt` / `check` / `test` / `clippy` 与 CPUI 版本红线 |

## 应用内更新

| 文档 | 说明 |
| --- | --- |
| [应用内更新](updates/in-app-update.md) | 检查调度、验签链与分安装方式升级策略 |
| [自动更新与签名密钥](updates/signing-key.md) | `UPDATE_PRIVATE_KEY` 格式、生成与 GitHub Secret 配置 |

## 构建与发布

| 文档 | 说明 |
| --- | --- |
| [CI 流程与 Release 资产](release/ci-and-assets.md) | 触发条件、草稿保护与 13 个发布资产 |
| [Apple Developer ID 签名与公证](release/apple-signing.md) | 证书、公证凭据与 Windows 签名说明 |
| [发版步骤](release/release-steps.md) | 版本号、标签与重试草稿 |
| [本地打包](release/local-packaging.md) | macOS / Windows / Linux 本地打包命令 |

## 其他

- [贡献指南](contributing.md)
- [开发规范与 CPUI 版本红线](../AGENTS.md)
- [开源协议](../LICENSE)
- 根目录 [README.md](../README.md)
