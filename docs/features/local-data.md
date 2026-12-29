# 本地数据与隐私

| 数据 | 存储方式 |
| --- | --- |
| 生成批次、图片资产、画布场景 | SQLite（`rusqlite` bundled） |
| 应用状态、通道配置、提示词模板、最近参数 | JSON |
| 生成图片与项目资源 | 应用资料目录 `assets/` 或项目目录 `assets/` |
| API Key | macOS Keychain / Windows Credential Manager |

- 设置窗口提供整库备份与「恢复最近备份」。
- 项目导出包与备份均不包含 API Key。
- 默认资料目录：macOS `~/Library/Application Support/ai-image-workbench`，Windows `%APPDATA%\ai-image-workbench`。

相关：[可移植的自包含项目格式](../design/project-format.md)

返回：[文档索引](../README.md)
