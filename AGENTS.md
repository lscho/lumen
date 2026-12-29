# AGENTS.md — Lumen（ai-image-workbench）

本文件供所有在本仓库工作的 AI 编码助手（WorkBuddy、Codex、Claude Code 等）阅读。做 CPUI 相关功能前请严格遵守下面的版本与文档规则。

## 项目概览

- Rust 原生桌面应用（macOS / Windows / Linux），使用 **CPUI** 即时模式 UI 框架，纯 CPU 渲染。
- 主要代码：
  - `src/main.rs`：应用状态、所有界面与交互逻辑、画布、本地 SQLite 存储（单文件较大，改动时保持现有组织方式，非必要不做大规模格式化）。
  - `src/api.rs`：OpenAI Images / Gemini / 兼容中转站接口请求。
  - `LICENSE`：Apache License 2.0 开源协议。
  - `scripts/`：macOS / Windows / Linux 打包脚本。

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

运行窗口验证界面（`src/main.rs` 改动后）：日常体验用 release（dev 构建未对依赖开优化，交互和画布动画偏慢）：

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

# 在 src/main.rs 里找项目已有的实现模式（最贴近本项目的写法）
rg -n "ui\.open_window|show_file_dialog" src/main.rs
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
   - **窗口 ID 与创建**：每个弹窗在 `src/main.rs` 中定义固定的 `xxx_window_id()`（`Window::named("lumen-...")`），加入 `secondary_window_ids()` 和 `Workbench::window_options()`（`Options::new("标题")`；需要时设 `.parent(父窗口)` 使其保持在父窗口上方并随父窗口关闭，独立工具窗不设 `parent` 以便黄灯独立最小化、绿灯独立全屏）。内容区根容器用 `ui.column().w_fill().h_fill().bg(...)` 铺满窗口（不要画浮层圆角卡片/遮罩），用 `ui.set_title(...)` 同步动态窗口标题。
   - **开关与焦点生命周期**：
     - 布尔标志（如 `show_local_redraw`、`category_form_open`）或状态项（`preview_item`、`pending_delete`）是唯一事实来源；业务代码只改标志或调用 `self.open_settings_window(ui)` 等入口。
     - `App::ui` 每帧末尾统一调用 `self.sync_windows(ui)`（用 `ui.open_window` 打开尚未打开的窗口、消费 `raise_windows` 前置已打开窗口；切勿对已打开窗口每帧重复 `open_window`，否则会抢键盘焦点）。注意 CPUI 0.2.0 runner 在普通点击帧后**不会**调用 `App::update`（除非窗口发生关闭或收到唤醒），因此打开/前置窗口必须走帧内的 `sync_windows` / `ui.open_window`。
     - `App::close_requested` 处理系统红灯/标题栏关闭并调用 `close_dialog_tree` 同步清回本窗口及子层状态，防止下一帧重开；窗口内部「取消」、保存成功、Esc 关闭时同样先调用 `self.close_dialog_tree(窗口ID)` 再 `ui.close_window()`。所有新增窗口内容必须在 `draw_secondary_window_for` 中分发。
     - 关闭主窗口时会关闭全部弹窗窗口并退出应用；窗口各自有独立上下文与系统焦点，键盘输入和 Esc 天然按窗口隔离。
     - **多弹窗共存红线（多层叠放）**：打开子层弹窗不得关闭或隐藏父层弹窗/主窗口（如：选择提示词模板 → 新建模板 → 添加分类可多至四层同时显示）。父子关系统一由 `Workbench::dialog_parent(id)` 决定（`.parent`、定位、`window_should_be_open`、关闭级联共用），子窗口相对父窗口错层定位（`window_geometry` 记录位置，`window_options` 叠加偏移并限制在 `work_area` 内）。子弹窗不会脱离父弹窗单独存在（`window_should_be_open` 递归检查父窗口）。内部主动关窗（Esc / 取消 / 保存 / 选择填入）必须先调用 `self.close_dialog_tree(窗口ID)` 清掉本窗口及所有子层状态，再 `ui.close_window()`（CPUI 的 `ui.close_window` 级联销毁子窗口时不会回调 `close_requested`，只清自身布尔状态会导致子窗口被 `sync_windows`/`reconcile_windows` 重新打开成孤儿窗口）。
   - **删除二次确认红线**：任何实体删除（提示词分类、提示词模板、接口配置、画布选中节点，以及后续新增的任何删除类操作）**严禁直接执行删除逻辑**，必须先调用 `self.request_delete(DeleteTarget::...)` 打开原生「确认删除」窗口（`confirm_dialog_window_id()`），展示后果说明并由「取消 / 确认删除」（支持 Esc 取消、Enter 确认）二次确认后，才允许在 `perform_pending_delete` 中执行实际删除。新增删除类型时必须扩展 `DeleteTarget`、`confirm_delete_details` 和 `perform_pending_delete`。
4. **自绘画布**：`ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| { ... })`，画笔方法见 `docs/cpui/src/ui/painter.rs`（`p.rect`、`p.rounded`、`p.line`、`p.circle`、`p.icon`、`p.text(font, (x, y), text, color)`、`p.size()`、`p.opaque()`），`p.response()` 取交互区域结果。项目无限画布已有完整实现，优先复用其坐标变换与绘制模式。
5. **视觉风格一致性（Lumen 深色专业风）**：
   - 沿用 `src/main.rs` 顶部调色板常量：`BG`(`#111216`)、`SURFACE`(`#1B1C22`)、`PANEL`(`#22232A`)、`MUTED`(`#2C2D35`)、`BORDER`(`#363842`)、`ACCENT`(`#A99BFF`)、`TEXT`(`#F2F2F5`)、`SUBTEXT`(`#A4A5B0`)、`GREEN`(`#64D5A2`)。
   - 不要在深色界面里混入 CPUI 默认浅色主题色；容器背景用 `.bg(Color)` / `.bg_surface()` / `.bg_muted()`，文字颜色用 `.text_color(Color)`，或沿用项目已有的样式辅助函数。字号使用项目现有的 `cpui::Font::ui(...)` / `.text_sm()` 体系。
   - 界面文案使用简体中文；应用已在 `main()` 中设置 `.locale(cpui::Locale::zh_cn())`。
   - UI 视觉布局改动前，先对照 `src/main.rs` 顶部调色板常量与既有页面的样式、间距和字号保持一致。

## 缓存维护

`docs/cpui/` 由 `scripts/sync_cpui_docs.py` 生成，**不要手工编辑其中自动生成的 `API_INDEX.md`**。

若用户要求升级 CPUI 版本：先修改 `Cargo.toml` 版本号并更新 `Cargo.lock`（确保离线或联网拉取成功），再执行：

```bash
python3 scripts/sync_cpui_docs.py
```

该脚本会自动读取 `Cargo.lock` 锁定的 `cpui` / `cpui-icons` 版本，重新拉取对应版本文档与 crates.io 精确源码并重建索引，同时自动修复相对链接。
