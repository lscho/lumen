# 通道能力显式声明

通道声明支持哪些分辨率粒度和蒙版编辑能力，界面据此动态渲染可选项。中转站优先走 OpenAI Images 兼容协议；Gemini 默认走原生 `generateContent` 并映射 `imageConfig.aspectRatio` / `imageSize`。能力不匹配时给出明确提示，而不是让请求静默改变语义。

- **智能分层拆层协议约束**：`ImageRequest.task` 显式区分 `Generate` / `DecomposeScene` / `DecomposeForeground`。拆层固定单次请求（忽略 `quantity`、HTTP 超时 360 秒）、不传 `temperature` / `topP` 等采样参数（Banana 3 会直接返回 HTTP 400）、`thinkingConfig.thinkingLevel = "HIGH"`；整图拆层 `imageConfig.background = "AUTO"` 保证背景层不透明，单层二次细拆设 `"TRANSPARENT"` 只取透明子层。Gemini 原生协议收集 `parts` 中全部非 `thought` 的 `inlineData`（普通生图仍只取首张），返回不足 2 张时明确报错提示改用 Gemini 原生渠道。OpenAI 兼容中转走 `/images/edits` 强制 `n=1` 并收集 `data[]` 全部条目，若中转站只回单张合成图会明确提示，不生成单层假拆层。栅格拆层按实际返回图层张数分别计费。

相关：[生成工作台](../features/studio.md) · [本地数据与隐私](../features/local-data.md)

返回：[文档索引](../README.md)
