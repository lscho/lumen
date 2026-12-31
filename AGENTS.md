# AGENTS.md — Lumen（ai-image-workbench）

本文件供所有在本仓库工作的 AI 编码助手（WorkBuddy、Codex、Claude Code 等）阅读。做 CPUI 相关功能前请严格遵守下面的版本与文档规则。

## 项目概览

- Rust 原生桌面应用（macOS / Windows / Linux），使用 **CPUI** 即时模式 UI 框架，纯 CPU 渲染。
- 主要代码（按职责模块化组织）：
  - `src/main.rs`：**仅二进制入口**（crate 属性、`mod` 声明、`main()`、应用主题/图标/`Options`/locale 与更新器启动及退出收尾），**禁止**往里新增页面、弹窗或业务逻辑。
  - 目录与模块惯例：采用 `foo.rs` + `foo/`（同 `updates.rs` + `updates/`），不使用 `mod.rs`；**文件行数不设硬限制**，按领域职责与可读性选择落点，不要为凑行数拆散内聚逻辑。
  - `Workbench` 共享状态结构体定义在 `src/app/state.rs`（跨模块字段/方法用 `pub(crate)`）；各业务模块在各自文件中编写 `impl Workbench` 方法块，**新增方法必须放到对应业务模块文件**，不要堆回 `app/state.rs` 或 `src/main.rs`。
  - 分层原则：**领域分包不变，层内区分「视图/交互适配（可接触 `Ui`）」与「功能/状态逻辑（禁止接触 `Ui`）」**。功能方法不接收 `Ui` 参数；文件对话框、`toast`、`request_repaint`、窗口开关与退出留在视图/交互适配文件。详见下文「UI 层与功能层边界约定」。
  - 纯数据/算法与底层模块：`src/api.rs`（OpenAI Images / Gemini / 兼容中转站接口请求）、`src/layers.rs`（分层/细分图像处理算法）、`src/psd.rs`（PSD 编码）、`src/updates.rs` + `src/updates/`（更新核心与平台安装实现，保持相对路径宏所在位置不变）。
  - `LICENSE`：Apache License 2.0 开源协议。
  - `scripts/`：macOS / Windows / Linux 打包脚本。

### 模块职责归属表（新增代码放这里）

| 模块 | 职责与包含内容 |
|---|---|
| `src/app/config.rs` | `AppState`、`Channel`、`PromptTemplate`、模型/粒度清洗与 serde 默认值 |
| `src/app/state.rs` | `Workbench` 结构体（字段按域分组注释，纯状态不含 `Ui`）、`new`/`theme`/`save`/`flush_prompt_save`、`queue_toast` 主窗口提示队列 |
| `src/app/window_spec.rs` | 各原生弹窗 `xxx_window_id()`、`secondary_window_ids()`、`settings_window_options`、`dialog_parent`、`window_should_be_open`、`window_options` |
| `src/app/windows.rs` | 窗口几何记录、`reset_dialog_state`/`close_dialog_tree`/`close_all_dialog_states`、`reconcile_windows`/`sync_windows`、`draw_secondary_window_for`、`impl App for Workbench` |
| `src/app/shell.rs` | 顶栏 `draw_topbar`、主窗口框架 `draw_main_window`、原图预览窗口 `draw_preview_window` |
| `src/app/delete.rs` / `src/app/delete_window.rs` | 删除二次确认功能（`delete.rs`：`DeleteTarget`、`request_delete`、`confirm_delete_details`、`perform_pending_delete` 等，不含 `Ui`）；确认删除原生窗口视图 UI（`delete_window.rs`） |
| `src/storage/` | `store.rs`（`Store` state.json 读写与整库备份恢复、`app_data_dir`）、`paths.rs`（存储/下载目录解析展开、位图读取、存储目录设置方法）、`credentials.rs`（`CredentialStore` Keychain/Credential Manager）、`db.rs`（SQLite 历史批次与画布场景） |
| `src/studio/` | `page.rs`（工作台 `draw_studio`，含并发生图占位区）、`params.rs`（参数面板 `draw_parameter_panel`）、`widgets.rs`（比例卡片/参数 chip/结果卡片/占位卡片）、`ratio.rs`（纯比例像素换算）、`reference.rs`（参考图与 `@` 提及）、`channels.rs`（接口模型规范化与拉取、接口表单纯逻辑）、`generation.rs`（并发生图批次调度、结果入库、连接测试） |
| `src/projects/` | `model.rs`（`project.json` 格式与安全校验）、`manager.rs`（项目创建/导入/切换/持久化/导出）、`ui.rs`（项目页与项目表单窗口） |
| `src/canvas.rs` + `src/canvas/` | 画布数据模型与常量（`canvas.rs`）；纯画布逻辑（`scene.rs` 场景同步/撤销/几何命中/缩放批次、`actions.rs` 动作状态变更/原图文件保存/图片导入业务）；视图与输入适配（`view.rs` 画布表面与图层绘制、`toolbar.rs` 工具条/Dock/右键菜单、`input.rs` 快捷键/指针拖拽/文件对话框与 toast 适配） |
| `src/redraw.rs` + `src/redraw/` | 重绘枚举与工具小部件（`redraw.rs`）；`session.rs`（蒙版笔刷/撤销重做/模型选择/提交）、`window.rs`（局部/整图重绘窗口）、`ai_window.rs`（画布 AI 窗口） |
| `src/layer_split.rs` + `src/layer_split/` | 纯状态与类型模型（`layer_split.rs`）；纯功能会话（`session.rs` 分层/细分任务与状态轮询、`export.rs` 导出与置入画布、`tasks.rs` 任务目录保存/历史任务列表加载/后台保存轮询与打开历史任务，均接收 `cpui::Waker` 而不接收 `Ui`）；UI 视图与交互适配（`actions.rs` UI 动作分发/系统文件对话框与拖入处理、`page.rs` 智能分层页、任务记录面板与 chip 组件） |
| `src/prompts.rs` + `src/prompts/` | 纯分类/模板 CRUD 与分类规范化（`prompts.rs`，不含 `Ui`）；视图组件与页面（`widgets.rs` 分类行组件、`page.rs` 提示词库页、`picker.rs` 模板选择窗口、`editor.rs` 模板编辑器与分类表单窗口） |
| `src/settings.rs` + `src/settings/` | 设置窗口、设置页骨架与各分区 `draw_settings`（`settings.rs`，「接口」分区仅展示接口列表与添加入口）；`interface_form.rs`（添加/编辑接口原生表单弹窗视图，纯表单逻辑在 `src/studio/channels.rs`）、`widgets.rs`（模型编辑器/粒度 chips/目录编辑器）、`data.rs`（备份/恢复入口）、`key_dialog.rs`（API Key 窗口） |
| `src/history.rs` | 生成记录页 `draw_history` 与时间格式化 |
| `src/update_ui.rs` + `src/update_ui/` | 更新弹窗纯视图映射 `update_dialog_view`/`update_ui_action` 与无 `Ui` 的更新状态流转/轮询/主按钮动作（`update_ui.rs`，返回布尔或 `UpdateWindowCommand` 交由视图执行 repaint/quit/close）；软件更新卡片与更新弹窗视图（`update_ui/window.rs`） |
| `src/theme.rs`、`src/util.rs` | `theme.rs`：深 / 浅色 `Palette` 与线程局部当前调色板 `c()`、`LOGO_PNG` 图标字节、`dark_theme`/`light_theme` 与共用局部 Theme 构建器；`util.rs`：跨域小工具（图片尺寸适配、短标签） |
| `src/tests.rs` + `src/tests/` | 全部 `#[cfg(test)]` UI/窗口/存储/接口回归测试；多窗口离屏模拟器在 `harness.rs`，共享种子与点击辅助在 `fixtures.rs`，各域测试按模块分文件 |

### UI 层与功能层边界约定（分层红线）

CPUI 是即时模式 UI，但**功能逻辑不应依赖 `Ui`**。目录仍按领域分包，领域内部按职责分文件：

1. **视图 / 交互适配文件（允许接触 `Ui`）**：
   - 各类页面与窗口视图（`draw_*`、`* /page.rs`、`* /window.rs`、`projects/ui.rs`、`app/shell.rs`、`settings.rs`、`settings/widgets.rs`、`studio/params.rs`、`studio/widgets.rs` 等）；
   - 输入与对话框适配文件：`app/windows.rs`（窗口生命周期与 `App` trait）、`app/delete_window.rs`（确认删除窗口视图）、`canvas/input.rs`（键鼠/快捷键/文件对话框轮询/toast）、`layer_split/actions.rs`（`LayerUiAction` 分发、系统文件对话框与拖入处理）、`redraw/window.rs`（重绘窗口视图、指针涂抹光标与 `submit_local_redraw` 视图适配）、`update_ui/window.rs`（更新弹窗视图与 `quit`/`close_window` 执行）。
   - **职责**：布局与绘制、键鼠输入解释、打开 `ui.show_file_dialog` 并轮询 `file_dialog_result`/`file_dialog_outcome`/`dropped_files`、弹出 toast、请求 `request_repaint*`、开关原生窗口。处理完输入后调用**不带 `Ui`** 的功能方法。
2. **功能 / 状态逻辑文件（禁止出现 `Ui` 类型）**：
   - 只做参数校验、修改 `self` 状态/配置、`Store`/`Database`/文件落盘、起后台线程与 `mpsc` 收发、纯计算；校验失败返回 `Err(String)` 或在修改任何状态前提前返回，不弹 toast。
   - 后台工作线程需要唤醒界面时，由调用方（视图层）传 `cpui::Waker` 参数（视图侧用 `ui.waker()` 取值）给纯功能方法，工作线程结束调用 `waker.wake()`；**不要把 `Ui` 传进线程或存进 `Workbench`**。
   - 主窗口异步任务的完成提示通过 `self.queue_toast(文案, ToastLevel, key)` 入队，由主窗口视图末尾的 `flush_ui_toasts(ui)`（位于 `src/app/shell.rs`）在同一帧消费；需要定期重绘时由纯轮询方法返回 `bool`，视图侧据此调用 `ui.request_repaint_after(...)`。
3. **toast 窗口局部性红线（CPUI 0.2.0 实测机制）**：
   - `ui.toast` 写入的是**当前窗口 `Context`** 的提示列表，不同原生窗口互不共享。
   - `ui_toasts` 队列只在主窗口 `draw_main_window` 末尾消费，因此**只有原本就在主窗口弹出的 toast** 才能走 `queue_toast`；其他原生窗口（如局部重绘窗口 `redraw/window.rs`）的提示**必须留在该窗口的视图适配方法里直接调用本窗口的 `ui.toast`**，禁止跨窗口改队列，否则提示会弹错窗口或随窗口关闭丢失。
4. **纯功能文件自检（这些文件当前已实测零 `Ui` 标识符）**：新增纯功能方法或新建纯功能模块时必须保持该约束；下面命令执行后**应无任何输出且退出码为 0**（若打印行则代表违规）：

```bash
! rg -n '\bUi\b' \
  src/api.rs src/layers.rs src/psd.rs \
  src/app/config.rs src/app/state.rs src/app/delete.rs src/app/window_spec.rs \
  src/storage/store.rs src/storage/paths.rs src/storage/credentials.rs src/storage/db.rs \
  src/studio/ratio.rs src/studio/reference.rs src/studio/channels.rs src/studio/generation.rs \
  src/projects/model.rs src/projects/manager.rs \
  src/canvas.rs src/canvas/scene.rs src/canvas/actions.rs \
  src/redraw/session.rs \
  src/layer_split.rs src/layer_split/session.rs src/layer_split/export.rs src/layer_split/tasks.rs \
  src/prompts.rs src/update_ui.rs src/settings/data.rs \
  src/theme.rs src/util.rs
```

## 构建与自检命令

本项目依赖离线缓存即可构建，CI 要求 `fmt` 与 `clippy -D warnings` 零警告：

```bash
# 日常快速检查
cargo check --offline --locked

# 提交前对齐 CI 的四项检查
cargo fmt --all -- --check
cargo check --offline --locked
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
```

运行窗口验证界面（`src/` 下界面或交互代码改动后）：日常体验用 release（dev 构建未对依赖开优化，交互和画布动画偏慢）：

```bash
cargo run --release --offline
# 需要排查 CPUI 重绘问题时：
CPUI_TRACE=1 cargo run --release --offline
```

> 不要修改 `vendor/owned_ttf_parser`（本地 `[patch.crates-io]` 依赖），非用户明确要求不要升级 `Cargo.lock` 里的 `cpui` 版本。

## CPUI 版本红线（最重要）

- 项目 `Cargo.toml` / `Cargo.lock` 锁定的是 **`cpui = 0.2.0`**（`cpui-icons = 0.2.0`）。
- CPUI 官方最新已发布到 **0.4.x**；`https://cpui.io`、`https://docs.rs/cpui` 默认版本和 GitHub `main` 分支都是新版文档，**API 与 0.2.0 存在差异**。
- **禁止**凭记忆或照搬 0.4 文档写组件/方法。写任何 CPUI 代码前，必须查阅本地缓存的 **0.2.0** 文档与源码（见下节）。

## 本地 CPUI 文档缓存（`docs/cpui/`，对应 0.2.0）

`docs/cpui/` 已缓存完整的中英文官方指南、API 速查索引、全部带 rustdoc 注释的 0.2.0 源码、官方示例和图标清单，离线可查，**优先于任何网络来源**。该目录由 `scripts/sync_cpui_docs.py` 本地生成并已加入 `.gitignore`，不纳入 git 索引：

| 文件/目录 | 用途与查阅时机 |
|---|---|
| `docs/cpui/API_INDEX.md` | **第一站**：自动从 0.2.0 源码生成的速查索引。含中文指南导航、67 个 `ui.*` 组件/容器入口签名、每个构建器的专有链式方法、`Style` 样式方法全集、297 个 `IconName` 分类清单 |
| `docs/cpui/zh-CN/guide.md` | 快速上手、App/Options 配置、`App` trait、帧循环与状态更新规则 |
| `docs/cpui/zh-CN/layout.md` | 布局、尺寸（`Sizing`）、容器内边距/间距、对齐、滚动、层叠 `overlay` |
| `docs/cpui/zh-CN/theming.md` | `Theme` 主题令牌、深浅色模式 `Appearance`、自定义主题色 |
| `docs/cpui/zh-CN/widgets.md` | 自定义组件三种方式：函数、`Widget` trait 构建器、自绘组件 |
| `docs/cpui/zh-CN/i18n.md` | `Locale`、多语言文本、中文界面配置 |
| `docs/cpui/zh-CN/performance.md` | 重绘机制、`request_repaint` / `request_repaint_after`、性能优化 |
| `docs/cpui/zh-CN/distribution.md` | macOS / Windows / Linux 打包、签名、应用包（打包改动时查阅） |
| `docs/cpui/zh-CN/notifications.md` | 系统通知（`cpui-notify` crate，当前项目未引入，引入前先确认） |
| `docs/cpui/src/ui/<组件>.rs` | 具体组件的完整方法签名与 rustdoc 可运行示例（如 `button.rs`、`text_input.rs`、`select.rs`、`popup.rs`、`table.rs`） |
| `docs/cpui/src/ui.rs`、`src/style.rs`、`src/theme.rs`、`src/window.rs`、`src/file_dialog.rs` | `Ui` 通用方法、链式样式底层、主题、窗口句柄与多窗口、文件对话框 API |
| `docs/cpui/src/ui/canvas.rs`、`src/ui/painter.rs` | 自绘画布 `Canvas` 与画笔 `Painter`（画点阵背景、节点连线、缩略图等） |
| `docs/cpui/examples/` | 官方示例：`hello.rs`、`canvas.rs`、`theme.rs`、`overlay.rs`、`windows.rs`、`i18n.rs`、`list.rs`、`icons.rs`、`common/`（组件画廊） |
| `docs/cpui/CHANGELOG.md` | 0.2.0 及更早版本的变更记录（升级评估时查阅） |

### 推荐的检索方式

使用 Grep（或 `rg`）在本地源码和索引中精确检索，不要整目录盲读大文件：

```bash
# 找某个组件的构造入口与签名
rg "pub fn (button|select)\b" docs/cpui/src/ docs/cpui/API_INDEX.md

# 找某类方法的可用参数 / 链式调用示例
rg -n "pub fn rounded" docs/cpui/src/style.rs

# 在各业务模块中找项目已有的实现模式（最贴近本项目的写法，如窗口生命周期在 src/app/windows.rs）
rg -n "ui\.open_window|show_file_dialog" src/
```

## 0.2.0 关键编码约定（与常见前端/CSS 直觉不同的地方）

1. **即时模式，结果在调用点返回**：
   - 按钮：`if ui.button("使用").small().primary().clicked() { ... }`（`clicked()`、`secondary_clicked()`、`double_clicked()` 等定义于 `Response` / `Element`）。
   - 输入/选择直接传 `&mut` 状态，用 `.changed()` / `.submitted()` 判断变化：
     `ui.text_input(&mut self.prompt).w_fill().changed()`、`ui.select(&mut self.channel, &choices).w_fill().changed()`、`ui.checkbox(&mut self.enabled, "启用")`、`ui.textarea(&mut self.prompt)`。
2. **内边距与间距属于容器（`Container`），不要挂在叶子组件上**：
   - 容器：`ui.row()`、`ui.column()`、`ui.card()`、`ui.scroll()`、`ui.grid(最小列宽)`、`ui.grid_cols(n)`、`ui.stack()`、`ui.flow()`。
     容器支持 `.p(16)`、`.px(16).py(8)`、`.gap(8)`、`.justify_end()`、`.items_center()`、`.w_fill()` 等，并用 `.children(|ui| { ... })` 放子组件。
   - 叶子组件（按钮、文字、输入框等返回 `Element`）：链式调组件专有方法 + `.m()` / `.mt()` 等**外边距**；需要内边距、底色或圆角包裹时，**在外层套一个 `ui.row()` / `ui.column()`**。
3. **弹窗红线：所有弹窗一律使用系统原生窗口，禁止右上角自绘关闭按钮，所有删除必须二次确认**（项目强制规范，禁止回退）：
   - **禁止**使用 `ui.dialog` / `ui.alert_dialog` / `ui.overlay` 实现模态弹窗或确认框，也**禁止**自绘“假红绿灯”或在弹窗内容右上角放 `X` 关闭按钮。所有弹窗（设置、局部/整图重绘、新建/导入项目、模板添加/编辑、选择提示词模板、分类添加/编辑、API Key、原图预览、画布 AI、删除二次确认等）都是独立的操作系统原生窗口。
   - **窗口 ID 与创建**：每个弹窗在 `src/app/window_spec.rs` 中定义固定的 `xxx_window_id()`（`Window::named("lumen-...")`），加入同文件的 `secondary_window_ids()` 和 `window_options()`（窗口内容渲染分发在同目录 `windows.rs` 的 `draw_secondary_window_for`，具体窗口 UI 放在所属业务模块；`Options::new("标题")`，需要时设 `.parent(父窗口)` 使其保持在父窗口上方并随父窗口关闭，独立工具窗不设 `parent` 以便黄灯独立最小化、绿灯独立全屏）。内容区根容器用 `ui.column().w_fill().h_fill().bg(...)` 铺满窗口（不要画浮层圆角卡片/遮罩），用 `ui.set_title(...)` 同步动态窗口标题。
   - **开关与焦点生命周期**：
     - 布尔标志（如 `show_local_redraw`、`category_form_open`）或状态项（`preview_item`、`pending_delete`）是唯一事实来源；业务代码只改标志或调用 `self.open_settings_window(ui)` 等入口。
     - `App::ui` 每帧末尾统一调用 `self.sync_windows(ui)`（用 `ui.open_window` 打开尚未打开的窗口、消费 `raise_windows` 前置已打开窗口；切勿对已打开窗口每帧重复 `open_window`，否则会抢键盘焦点）。注意 CPUI 0.2.0 runner 在普通点击帧后**不会**调用 `App::update`（除非窗口发生关闭或收到唤醒），因此打开/前置窗口必须走帧内的 `sync_windows` / `ui.open_window`。
     - `App::close_requested` 处理系统红灯/标题栏关闭并调用 `close_dialog_tree` 同步清回本窗口及子层状态，防止下一帧重开；窗口内部「取消」、保存成功、Esc 关闭时同样先调用 `self.close_dialog_tree(窗口ID)` 再 `ui.close_window()`。所有新增窗口内容必须在 `draw_secondary_window_for` 中分发。
     - 关闭主窗口时会关闭全部弹窗窗口并退出应用；窗口各自有独立上下文与系统焦点，键盘输入和 Esc 天然按窗口隔离。
     - **多弹窗共存红线（多层叠放）**：打开子层弹窗不得关闭或隐藏父层弹窗/主窗口（如：选择提示词模板 → 新建模板 → 添加分类可多至四层同时显示）。父子关系统一由 `Workbench::dialog_parent(id)` 决定（`.parent`、定位、`window_should_be_open`、关闭级联共用），子窗口相对父窗口错层定位（`window_geometry` 记录位置，`window_options` 叠加偏移并限制在 `work_area` 内）。子弹窗不会脱离父弹窗单独存在（`window_should_be_open` 递归检查父窗口）。内部主动关窗（Esc / 取消 / 保存 / 选择填入）必须先调用 `self.close_dialog_tree(窗口ID)` 清掉本窗口及所有子层状态，再 `ui.close_window()`（CPUI 的 `ui.close_window` 级联销毁子窗口时不会回调 `close_requested`，只清自身布尔状态会导致子窗口被 `sync_windows`/`reconcile_windows` 重新打开成孤儿窗口）。
   - **删除二次确认红线**：任何实体删除（提示词分类、提示词模板、接口配置、画布选中节点，以及后续新增的任何删除类操作）**严禁直接执行删除逻辑**，必须先调用 `self.request_delete(DeleteTarget::...)` 打开原生「确认删除」窗口（`confirm_dialog_window_id()`），展示后果说明并由「取消 / 确认删除」（支持 Esc 取消、Enter 确认）二次确认后，才允许在 `perform_pending_delete` 中执行实际删除。新增删除类型时必须扩展 `src/app/delete.rs` 中的 `DeleteTarget`、`confirm_delete_details` 和 `perform_pending_delete`（确认删除窗口视图在 `src/app/delete_window.rs`）。
4. **自绘画布**：`ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| { ... })`，画笔方法见 `docs/cpui/src/ui/painter.rs`（`p.rect`、`p.rounded`、`p.line`、`p.circle`、`p.icon`、`p.text(font, (x, y), text, color)`、`p.size()`、`p.opaque()`），`p.response()` 取交互区域结果。项目无限画布已有完整实现，优先复用其坐标变换与绘制模式。
5. **视觉风格一致性（Lumen 深 / 浅色语义令牌）**：
   - 颜色一律通过 `crate::theme::c()` 读取语义令牌（`c().bg`、`c().surface`、`c().panel`、`c().muted`、`c().border`、`c().accent`、`c().accent_dark`、`c().text`、`c().subtext`、`c().green`、`c().green_bg`、`c().warning` 等，完整字段见 `src/theme.rs` 的 `Palette`）；`App::ui` 每帧按 `ui.theme().is_dark()` 切换线程局部调色板，深 / 浅色自动生效，**禁止在视图里写死 `Color::hex(...)`**。
   - 新增视觉色值时同时补充 `DARK` 与 `LIGHT` 两套 `Palette` 字段，保持同一语义两套色阶一致。容器背景用 `.bg(c().xxx)`，文字颜色用 `.text_color(c().xxx)`，或沿用项目已有的样式辅助函数。字号使用项目现有的 `cpui::Font::ui(...)` / `.text_sm()` 体系。
   - 界面文案使用简体中文；应用已在 `main()` 中设置 `.locale(cpui::Locale::zh_cn())`。
   - UI 视觉布局改动前，先对照 `src/theme.rs` 调色板常量与对应业务模块中既有页面的样式、间距和字号保持一致。

## 缓存维护

`docs/cpui/` 由 `scripts/sync_cpui_docs.py` 生成，**不要手工编辑其中自动生成的 `API_INDEX.md`**。

若用户要求升级 CPUI 版本：先修改 `Cargo.toml` 版本号并更新 `Cargo.lock`（确保离线或联网拉取成功），再执行：

```bash
python3 scripts/sync_cpui_docs.py
```

该脚本会自动读取 `Cargo.lock` 锁定的 `cpui` / `cpui-icons` 版本，重新拉取对应版本文档与 crates.io 精确源码并重建索引，同时自动修复相对链接。
