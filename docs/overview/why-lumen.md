# 为什么选 Lumen

- **纯 CPU 即时模式 UI**：无 WebView、无 Electron、无 GPU 依赖，CPUI 0.2.0 直接绘制，依赖精简。
- **真正的原生多窗口**：设置、重绘、模板、项目、删除确认全部使用操作系统原生独立窗口，支持多层弹窗共存，不画遮罩或假红绿灯。详见 [原生窗口与窗口生命周期](../design/native-windows.md)。
- **深色专业视觉体系**：统一设计令牌与语义色，代码与视觉风格保持一致。详见 [深色视觉令牌](../design/visual-tokens.md)。
- **本地优先与密钥隔离**：SQLite 存批次、JSON 存状态、本地目录存图片；密钥仅交给系统凭据库。详见 [本地数据与隐私](../features/local-data.md)。
- **多协议通道抽象**：OpenAI Images 兼容、Gemini 原生 `generateContent`、Grok Imagine 与各类中转站统一接入，通道能力显式声明。详见 [通道能力显式声明](../design/channel-capabilities.md)。

返回：[文档索引](../README.md)
