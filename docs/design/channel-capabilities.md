# 通道能力显式声明

通道声明支持哪些分辨率粒度和蒙版编辑能力，界面据此动态渲染可选项。中转站优先走 OpenAI Images 兼容协议；Gemini 默认走原生 `generateContent` 并映射 `imageConfig.aspectRatio` / `imageSize`。能力不匹配时给出明确提示，而不是让请求静默改变语义。

相关：[生成工作台](../features/studio.md) · [本地数据与隐私](../features/local-data.md)

返回：[文档索引](../README.md)
