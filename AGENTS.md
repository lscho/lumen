# AGENTS.md — Lumen（ai-image-workbench）

本文件供所有在本仓库工作的 AI 编码助手（WorkBuddy、Codex、Claude Code 等）阅读。做 CPUI 相关功能前请严格遵守下面的版本与文档规则。

## 项目概览

- Rust 原生桌面应用（macOS / Windows / Linux），使用 **CPUI** 即时模式 UI 框架，纯 CPU 渲染。
- 主要代码：
  - `src/main.rs`：应用状态、所有界面与交互逻辑、画布、本地 SQLite 存储（单文件较大，改动时保持现有组织方式，非必要不做大规模格式化）。
  - `src/api.rs`：OpenAI Images / Gemini / 兼容中转站接口请求。
  - `design/`：界面设计规范（`DESIGN_SPEC.md`、`DESIGN_HANDOFF.md`），UI 视觉调整前先对照。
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

`docs/cpui/` 已缓存完整的中英文官方指南、API 速查索引、全部带 rustdoc 注释的 0.2.0 源码、官方示例和图标清单，离线可查，**优先于任何网络来源**：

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
rg -n "ui\.dialog|open_dialog|show_file_dialog" src/main.rs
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
3. **弹窗与对话框是 ID 驱动的**：
   - `ui.dialog("key").title("设置").children(|ui| { ... });`，配合 `ui.open_dialog("key")`、`ui.close_dialog("key")`、`ui.is_dialog_open("key")`。
   - 参考 `src/main.rs` 中 `self.show_key_dialog && !ui.is_dialog_open("key")` 的状态同步模式，避免开关抖动。
4. **自绘画布**：`ui.canvas(Sizing::FILL, Sizing::FILL).paint(|p| { ... })`，画笔方法见 `docs/cpui/src/ui/painter.rs`（`p.rect`、`p.rounded`、`p.line`、`p.circle`、`p.icon`、`p.text(font, (x, y), text, color)`、`p.size()`、`p.opaque()`），`p.response()` 取交互区域结果。项目无限画布已有完整实现，优先复用其坐标变换与绘制模式。
5. **视觉风格一致性（Lumen 深色专业风）**：
   - 沿用 `src/main.rs` 顶部调色板常量：`BG`(`#111216`)、`SURFACE`(`#1B1C22`)、`PANEL`(`#22232A`)、`MUTED`(`#2C2D35`)、`BORDER`(`#363842`)、`ACCENT`(`#A99BFF`)、`TEXT`(`#F2F2F5`)、`SUBTEXT`(`#A4A5B0`)、`GREEN`(`#64D5A2`)。
   - 不要在深色界面里混入 CPUI 默认浅色主题色；容器背景用 `.bg(Color)` / `.bg_surface()` / `.bg_muted()`，文字颜色用 `.text_color(Color)`，或沿用项目已有的样式辅助函数。字号使用项目现有的 `cpui::Font::ui(...)` / `.text_sm()` 体系。
   - 界面文案使用简体中文；应用已在 `main()` 中设置 `.locale(cpui::Locale::zh_cn())`。
   - UI 视觉布局改动前，先查看 `design/DESIGN_SPEC.md` 和 `design/DESIGN_HANDOFF.md` 中的规范。

## 缓存维护

`docs/cpui/` 由 `scripts/sync_cpui_docs.py` 生成，**不要手工编辑其中自动生成的 `API_INDEX.md`**。

若用户要求升级 CPUI 版本：先修改 `Cargo.toml` 版本号并更新 `Cargo.lock`（确保离线或联网拉取成功），再执行：

```bash
python3 scripts/sync_cpui_docs.py
```

该脚本会自动读取 `Cargo.lock` 锁定的 `cpui` / `cpui-icons` 版本，重新拉取对应版本文档与 crates.io 精确源码并重建索引，同时自动修复相对链接。
