# Lumen 设计交付说明

## 交付内容

`design/screens` 目录包含五套高保真静态页面，每套页面都有 PNG 预览和带标题语义信息的 SVG 便携预览。

- `01-studio-dark` 展示生成工作台、图生图参考图、四图结果和放入画布动作。
- `02-canvas-dark` 展示无限画布、自动展开批次、AI 操作面板和画布工具栏。
- `03-history-dark` 展示生成记录、搜索、筛选和批次复用。
- `04-prompts-dark` 展示提示词分类、变量模板、参数预设和模板操作。
- `05-settings-dark` 展示居中设置弹窗、供应商/接口分类导航、通道接口、密钥入口和本地资料库。

## 导出与复现

```bash
python3 design/generate_designs.py
```

脚本只使用仓库内的海岸灯塔素材和系统字体，不依赖网络资源。重新运行会覆盖 `design/screens` 中的 PNG 和 SVG。SVG 当前以内嵌 PNG 保留高保真外观，适合评审和交付预览，尚未拆成可编辑的矢量图层。

## 代码映射

| 设计区域 | Rust 入口 |
| --- | --- |
| 顶部导航 | `Workbench::draw_topbar` |
| 参数栏 | `Workbench::draw_parameter_panel` |
| 结果网格 | `Workbench::draw_studio` |
| 无限画布 | `Workbench::draw_canvas` |
| 生成记录 | `Workbench::draw_history` |
| 提示词库 | `Workbench::draw_prompts` |
| 设置弹窗 | `Workbench::draw_settings` |
| 局部重绘弹窗 | `Workbench::draw_local_redraw_editor` |
| 模板弹窗 | `Workbench::draw_template_dialog` |

## 资产说明

示例结果图放在 `assets/coast-A.png` 到 `assets/coast-D.png`。运行客户端后，示例图会复制到本地应用资料目录的 `assets` 子目录，方便后续项目导出和数据库资产记录。

## 已实现范围

- CPUI 深色主题与顶栏导航
- 文生图和图生图模式
- GPT Image、Gemini、Grok Imagine 选择器
- Sub2API、官方直连和 Gemini 原生通道配置入口
- 两列四图结果布局
- 无限画布点阵、缩放、手抓平移、节点选择、新增、删除和批次分组折叠
- 无限画布节点直接显示本地资源，选中节点可以执行变体、扩展画面和重绘
- 无限画布左上角保留一级页面下拉菜单，不显示独立的返回按钮
- 生成记录从 SQLite 读取，支持搜索、完成状态筛选、收藏和参数复用
- 提示词库支持分类、变量识别、收藏、新建、编辑、删除和参数预设
- 设置弹窗支持分类导航、接口地址、异步连接测试、Keychain / Credential Manager 密钥入口、整库备份和恢复
- SQLite 批次、资产和画布场景记录
- JSON 状态持久化，包含最近使用通道
- 项目导出会复制图片到独立项目目录，导入时恢复画布场景和资源
- OpenAI Images 兼容生成与编辑、Gemini 原生 `generateContent`、Grok Imagine 兼容入口
- 设置弹窗和局部重绘弹窗共用平台化窗口按钮，macOS 使用左上角交通灯，Windows 和 Linux 使用右上角关闭按钮

## 后续工程项

- 在真实 Windows 环境完成窗口、字体、凭据存储和打包验证。
- 为画布补齐框选、图层管理和撤销重做。
- 根据各服务商最新响应格式继续扩展 API 错误处理和能力声明。
