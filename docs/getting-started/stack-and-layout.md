# 技术栈与目录结构

- **Rust 2024**（MSRV 1.89）· **CPUI 0.2.0**（纯 CPU 即时模式 UI）· `rusqlite`（bundled）· `serde` / `serde_json` · `ureq 3.3`（rustls）· `ed25519-dalek`（更新验签）· `roxmltree`（更新源解析）· `sha2` · `chrono` · `uuid` · `base64` · `image`（PNG/JPEG/WebP 解码与分层图像处理）

源码按领域模块组织（`foo.rs` + `foo/`，不使用 `mod.rs`；`Workbench` 各业务方法分散在对应模块的 `impl Workbench` 块中），领域内部再区分**视图/交互适配文件**（绘制、键鼠、文件对话框、toast 与窗口开关）与**不含 `Ui` 的功能/状态逻辑文件**（纯功能文件清单与自检命令见 `AGENTS.md`「UI 层与功能层边界约定」）：

```text
.
├── src/
│   ├── main.rs              # 纯二进制入口：模块声明、主题/图标/Options 与启动收尾
│   ├── theme.rs             # 深 / 浅色 Palette 与 c() 动态取色、应用图标 LOGO_PNG、共用主题构建器
│   ├── util.rs              # 跨领域小工具（图片尺寸适配等）
│   ├── app.rs / app/        # Workbench 状态定义与初始化、配置模型、原生窗口生命周期与父子层级、顶栏外壳、删除二次确认
│   ├── storage.rs / storage/# state.json 持久化、存储路径解析、Keychain/Credential Manager 凭据、SQLite 数据库
│   ├── studio.rs / studio/  # 生成工作台页面、参数面板、比例尺寸换算、参考图、通道模型拉取、生成任务
│   ├── projects.rs / projects/ # 自包含画布项目格式、创建/导入/导出、项目页与表单窗口
│   ├── canvas.rs / canvas/  # 无限画布数据模型、场景与撤销、画布绘制、工具条/Dock、快捷键动作与指针交互
│   ├── redraw.rs / redraw/  # 局部蒙版/整图重绘会话与蒙版算法、重绘窗口、画布 AI 窗口
│   ├── layer_split.rs / layer_split/ # 智能分层状态、分层/细分会话、PSD/PNG 导出、页面交互与 UI
│   ├── layers.rs            # 分层/细分的纯图像处理与缓存算法
│   ├── psd.rs               # PSD 文件编码与合成像素计算
│   ├── history.rs           # 生成记录页（搜索、筛选、收藏、复用参数）
│   ├── prompts.rs / prompts/# 提示词模板与分类 CRUD、提示词库页、模板选择器与编辑器窗口
│   ├── settings.rs / settings/ # 设置窗口与设置页各分区（接口 / 通用 / 数据 / 关于）、模型/粒度编辑器、API Key 窗口与备份恢复入口
│   ├── update_ui.rs / update_ui/ # 软件更新的视图映射、更新动作与更新弹窗/卡片 UI
│   ├── updates.rs / updates/# 自动更新核心：检查调度、Ed25519 验签、下载与退出后安装，及三平台实现
│   ├── api.rs               # OpenAI Images 兼容 / Gemini 原生 / 图层拆分图像请求与响应解析
│   └── tests.rs / tests/    # 回归测试：多窗口离屏模拟器 harness、共享 fixtures、各领域测试模块
├── docs/                    # 当前项目文档（见 docs/README.md）
│   └── cpui/                # CPUI 0.2.0 本地离线缓存，不纳入 git
├── scripts/                 # 打包、签名、图标生成与文档同步脚本
├── assets/                  # 应用图标与示例图片
├── AGENTS.md                # 开发约束、模块归属表与 CPUI 版本红线
├── LICENSE                  # Apache License 2.0
└── .github/workflows/       # CI 检查与多平台 Release 构建
```

返回：[文档索引](../README.md)
