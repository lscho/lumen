# Lumen

![Rust](https://img.shields.io/badge/Rust-1.89%2B-000000?style=flat-square&logo=rust&logoColor=white)
![CPUI](https://img.shields.io/badge/CPUI-0.2.0-A99BFF?style=flat-square)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-2C2D35?style=flat-square)
![Local First](https://img.shields.io/badge/local--first-64D5A2?style=flat-square)
![License](https://img.shields.io/badge/license-Apache--2.0-6CA6FF?style=flat-square)

**本地优先的 AI 生图工作台** —— 纯 CPU 渲染、原生系统窗口、无限画布、多通道兼容。

Lumen 是一款用 Rust 与 [CPUI](https://cpui.io) 构建的桌面端 AI 生图客户端。你可以在独立工作台完成文生图 / 图生图与批量对比，把满意的结果直接送入无限画布继续做变体、扩展与重绘；生成批次、提示词模板、画布项目和 API 密钥全部留在本地，导出的项目包不包含任何密钥。

## 为什么选 Lumen

- **纯 CPU 即时模式 UI**：无 WebView、无 Electron、无 GPU 依赖，CPUI 0.2.0 直接绘制，依赖精简。
- **真正的原生多窗口**：设置、重绘、模板、项目、删除确认全部使用操作系统原生独立窗口，支持多层弹窗共存，不画遮罩或假红绿灯。
- **深色专业视觉体系**：统一设计令牌与语义色，设计稿、设计规范与代码同源。
- **本地优先与密钥隔离**：SQLite 存批次、JSON 存状态、本地目录存图片；密钥仅交给系统凭据库。
- **多协议通道抽象**：OpenAI Images 兼容、Gemini 原生 `generateContent`、Grok Imagine 与各类中转站统一接入，通道能力显式声明。

## ✨ 功能特性

### 生成工作台

- 文生图 / 图生图双模式，支持 1 / 2 / 3 / 5 张或自定义批量生成，四图结果网格并排对比。
- **比例与分辨率**：9 种预设比例 + `21:9` / `9:21` + 内联自定义整数比 `W:H` + 自动比例；比例图标按真实宽高比缩放绘制。`1K / 2K / 4K / 8K` 粒度仅显示当前接口支持的档位，并实时换算实际像素尺寸；切换接口时自动回退到受支持的粒度。
- **多通道接入**：GPT Image、Gemini、Grok Imagine 选择器，支持官方直连、Gemini 原生及 Sub2API 等 OpenAI 兼容中转站，提供异步连接测试。
- **画布级 AI 编辑**：局部蒙版重绘（涂抹、撤销 / 重做、预览色）、整图重绘、变体与画面扩展。通道不支持蒙版时明确提示，不静默降级成整图重绘。
- 批量生成只补足缺失结果，已成功的图片保留在同一批次；`⌘ + Enter`（Windows `Ctrl + Enter`）快速生成。

### 无限画布与项目

- 点阵背景、手抓平移、40%–200% 缩放、拖拽框选 / `Shift` 多选、节点拖拽与批次分组折叠。
- 图层面板与层级调整、撤销 / 重做（`⌘Z` / `⌘⇧Z`）、全选 / 选择 / 抓手（`⌘A` / `V` / `H`）。
- 节点直接渲染本地图片资源，选中节点即可打开 AI 操作面板执行变体、扩展画面或重绘。
- **自包含项目目录**：项目保存为 `project.json` + `assets/`；新建项目必须选择空目录，导入项目在原位置打开，支持项目间切换与导出独立项目副本，兼容旧版单文件 JSON 项目。

### 生成记录与提示词库

- SQLite 批次记录，支持关键词搜索、完成状态筛选、收藏，以及「复用」参数回到生成工作台。
- 提示词模板仅包含标题、分类、内容三项；分类支持自定义添加 / 编辑 / 删除。
- 模板选择器支持多层窗口共存：「选择模板 → 新建模板 → 添加分类」可同时显示，保存后自动切换分类并高亮新模板。

### 本地数据与隐私

| 数据 | 存储方式 |
| --- | --- |
| 生成批次、图片资产、画布场景 | SQLite（`rusqlite` bundled） |
| 应用状态、通道配置、提示词模板、最近参数 | JSON |
| 生成图片与项目资源 | 应用资料目录 `assets/` 或项目目录 `assets/` |
| API Key | macOS Keychain / Windows Credential Manager |

- 设置窗口提供整库备份与「恢复最近备份」。
- 项目导出包与备份均不包含 API Key。
- 默认资料目录：macOS `~/Library/Application Support/ai-image-workbench`，Windows `%APPDATA%\ai-image-workbench`。

## 🎨 设计特色

### 1. 原生窗口与可追溯的窗口生命周期

所有弹窗通过固定 `Window::named("lumen-...")` 创建为操作系统原生独立窗口，**不使用** `ui.dialog` / `ui.alert_dialog` / `ui.overlay`，内容区不放置自绘关闭按钮或假红绿灯。

- 父子归属统一由 `dialog_parent` 决定；子窗口相对父窗口错层定位并约束在当前显示器工作区内，不产生正中心遮挡。
- `sync_windows` 负责打开与前置，`close_dialog_tree` 在主动关闭 / 系统红灯关闭时同步清理本窗口及所有子层状态，避免级联销毁后出现孤儿窗口。
- **删除二次确认是强制规范**：分类、模板、接口配置、画布节点的删除都必须先经原生「确认删除」窗口；画布节点删除后仍保留原图文件并支持 `⌘Z` 撤销。

### 2. 一致的深色视觉令牌

主色板定义于 `src/main.rs` 顶部常量，界面样式与间距在各绘制函数中保持统一。

| Token | 色值 | 语义 |
| --- | --- | --- |
| `BG` | `#111216` | 主画布与页面底色 |
| `SURFACE` | `#1B1C22` | 顶栏、参数栏、工具栏 |
| `PANEL` | `#22232A` | 卡片、输入框、浮层 |
| `BORDER` | `#363842` | 默认描边与分隔线 |
| `ACCENT` | `#A99BFF` | 主按钮、选中态、焦点环 |
| `GREEN` | `#64D5A2` | 完成状态与本地保存状态 |
| `TEXT` / `SUBTEXT` | `#F2F2F5` / `#A4A5B0` | 主要信息 / 次要信息 |

大面积深色底降低长时间创作的视觉疲劳，紫色标识主要行动与选中态，绿色标识成功与本地保存；重要状态同时使用文字与颜色表达，不依赖单一颜色。

### 3. 通道能力显式声明

通道声明支持哪些分辨率粒度和蒙版编辑能力，界面据此动态渲染可选项。中转站优先走 OpenAI Images 兼容协议；Gemini 默认走原生 `generateContent` 并映射 `imageConfig.aspectRatio` / `imageSize`。能力不匹配时给出明确提示，而不是让请求静默改变语义。

### 4. 可移植的自包含项目格式

画布项目以 `project.json` + 相对路径 `assets/` 目录落盘，保存节点、生成参数、缩放与平移状态；导入时在原位置打开，不复制也不移动文件，导出项目副本时同样保持资源相对路径。项目包不含 API Key，并兼容旧版单文件 JSON 项目。

## 🧱 技术栈与目录结构

- **Rust 2024**（MSRV 1.89）· **CPUI 0.2.0**（纯 CPU 即时模式 UI）· `rusqlite`（bundled）· `serde` / `serde_json` · `ureq 3.3`（rustls）· `ed25519-dalek`（更新验签）· `roxmltree`（更新源解析）· `sha2` · `chrono` · `uuid` · `base64`

```text
.
├── src/
│   ├── main.rs              # 应用状态、界面与交互、无限画布、SQLite 与本地存储
│   ├── updates.rs           # 自动更新核心：检查调度、Ed25519 验签、下载与退出后安装
│   ├── updates/             # macOS / Windows / Linux 平台安装实现与 PowerShell 更新脚本
│   └── api.rs               # OpenAI Images 兼容 / Gemini 原生请求与响应解析
├── docs/cpui/               # 0.2.0 官方指南、API 索引、完整源码与示例（离线缓存）
├── scripts/                 # macOS / Windows / Linux 打包与图标生成脚本
├── assets/                  # 应用图标与示例图片
├── AGENTS.md                # 开发约束与 CPUI 版本红线
├── LICENSE                  # Apache License 2.0
└── .github/workflows/       # CI 检查与多平台 Release 构建
```

## 🚀 快速开始

**前置条件**：Rust ≥ 1.89；依赖已缓存时可完全离线构建，首次构建需联网拉取 crates 或使用本地缓存。

```bash
# 日常体验与性能验证推荐 release 构建
cargo run --release --offline

# 开发构建（含调试符号，交互和画布渲染偏慢）
cargo run --offline

# macOS 也可以直接打开已打包的应用
open target/Lumen.app

# 排查 CPUI 不必要的重绘
CPUI_TRACE=1 cargo run --release --offline
```

首次使用：点击右上角设置（或 `⌘,`）→「接口」新增接口，填写名称、模型、地址、协议与支持的粒度 → 设为默认并设置 API Key →「测试连接」→ 回到工作台按 `⌘ + Enter`（Windows `Ctrl + Enter`）生成。

## ✅ 开发校验

提交前请对齐 CI 的四项检查（零 `fmt` 差异、零 Clippy 警告）：

```bash
cargo fmt --all -- --check
cargo check --offline --locked
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
```

> 项目锁定 `cpui = 0.2.0`，API 与新版文档存在差异。编写 UI 代码前请先查阅 [`docs/cpui/API_INDEX.md`](docs/cpui/API_INDEX.md) 与 [`AGENTS.md`](AGENTS.md)，不要照搬 0.4.x 文档。

## 🔄 应用内更新

Lumen 内置了与 Winc 相同思路的更新器（Sparkle 兼容 appcast 格式 + Ed25519 签名），在「设置 → 关于 → 软件更新」中管理：

- **触发时机**：启动 5 秒首检、此后每 24 小时检查一次（电脑睡眠唤醒后补查）、手动「检查更新」。「自动检查更新」开关默认开启并保存在 `state.json` 中。
- **安全校验链**：先验证 appcast 末尾的 Sparkle 签名注释，再筛选本机系统与架构版本，比较语义化版本号（支持 `X.Y.Z-beta.N` 预发布版本）；下载时限制字节数并报告进度，下载后核对长度、Ed25519 签名，并在安装前复核 SHA-256 防止调包。
- **分安装方式的升级策略**（与 Winc 一致：可安全原地升级的自动装，其余只提醒）：

| 平台 | 产物 | 应用内更新方式 |
| --- | --- | --- |
| macOS | `.dmg`（手动下载安装）/ `Lumen.app` | `.app` 位于可写目录（非磁盘映像 `/Volumes`、非 `target` 构建目录）时支持原地更新：下载更新 ZIP 验签 → 解压到同卷隐藏暂存目录 → 校验版本与 `codesign` → 退出后原子替换（失败自动回滚旧版）并重启 |
| Windows | `-windows-x64-setup.exe`（NSIS 当前用户安装包） | 支持应用内下载验签，退出后由系统 PowerShell 持文件锁复核 SHA-256、执行 `/S /D=...` 静默安装并重启 |
| Windows | `-windows-x64-portable.zip`（便携包） | 无 `lumen-installation` 安装标记 → 只提醒并一键打开对应版本发布页 |
| Linux | `linux-x86_64.AppImage` | `APPIMAGE` 环境下原地原子 `rename` 替换（先测目录可写），退出后启动新版 AppImage |
| Linux | `linux-amd64.deb` | 由包管理器安装，应用内只提醒并打开下载页 |

- **顶栏提示**：发现新版本后顶栏出现「新版本 x.y.z」按钮，点击进入「关于」页；下载完成显示「重启并安装」。
- **失败不静默**：上次退出安装失败会写入 `install-error.log`，下次启动在「软件更新」中直接显示原因，避免无提示死循环；升级只替换程序文件，不触碰 `Application Support` / `%APPDATA%` 中的资料库与配置。

## 📦 构建与发布

工作流：`.github/workflows/build.yml`（架构与密钥管理参考 Winc）。

| 触发方式 | 行为 |
| --- | --- |
| 推送 `main` / 提交 PR | 仅运行质量门禁：`fmt`、编译、`cargo test`、Clippy、Node 签名测试与 Node→Rust 跨语言验签测试 |
| 推送 `vX.Y.Z` 或 `vX.Y.Z-beta.N` 标签 | 强校验标签版本 == `Cargo.toml` `version` 且提交在 `main` 历史中 → 四平台构建打包 → 干净环境用 `UPDATE_PRIVATE_KEY` 统一签名并核对与 `release/updates.pub` 匹配 → 生成 `SHA256SUMS` → **先创建草稿 Release 上传核对，确认 13 个资产齐全后再转公开**（含 `-` 的版本标为 prerelease）。已公开的同名 Release 拒绝覆盖 |
| Actions 手动运行，留空 `retry_tag` | **演练构建**：四平台真实打包（ad-hoc 签名、不公证），用每次随机生成的临时更新密钥跑通签名与校验流程，仅上传可下载的 Actions 工件，不创建 GitHub Release |
| Actions 手动运行，填写 `retry_tag` | 按已有标签的不可变提交 SHA 重跑打包与签名，仅允许覆盖**尚未公开**的草稿 Release |

每个正式 Release 包含 13 个资产：

```text
Lumen-<version>-macos-arm64.dmg      Lumen-<version>-macos-arm64.zip   # ZIP 供应用内更新解压
Lumen-<version>-macos-x64.dmg        Lumen-<version>-macos-x64.zip
Lumen-<version>-windows-x64-setup.exe     Lumen-<version>-windows-x64-portable.zip
Lumen-<version>-linux-x86_64.AppImage     Lumen-<version>-linux-amd64.deb
appcast-macos-aarch64.xml   appcast-macos-x86_64.xml
appcast-windows-x86_64.xml  appcast-linux-x86_64.xml
SHA256SUMS
```

### 自动更新与签名密钥（`UPDATE_PRIVATE_KEY`）

更新签名是独立于 Apple / Windows 代码签名的第二层保障（Ed25519），客户端只信任内嵌公钥 `release/updates.pub`。

1. **密钥格式**：与 Winc 的 `WINC_UPDATE_PRIVATE_KEY` 完全一致——**32 字节 Ed25519 种子（seed）的标准 Base64**（固定 44 个字符、以 `=` 结尾）。不要填 PEM 文本或旧版 96 字节 Sparkle 导出格式。
2. **生成或轮换密钥**（仅首次或新建 fork 时执行一次）：

   ```bash
   node scripts/generate_update_key.mjs
   # 公钥写入 release/updates.pub（提交到 git，随客户端分发）
   # 私钥以 0600 权限写入 ~/.lumen-update-private-key（绝不打印到屏幕、绝不提交 git）
   ```

3. **配置到 GitHub**：
   - 打开仓库 **Settings → Secrets and variables → Actions → Secrets → New repository secret**。
   - Name 填 **`UPDATE_PRIVATE_KEY`**，Secret 粘贴私钥文件内容（44 字符单行，不带换行和引号）。
   - 当前 `build.yml` 直接从仓库级 Secret `${{ secrets.UPDATE_PRIVATE_KEY }}` 读取，且**只在真正发布的签名步骤**通过 `env:` 注入，不在构建/打包 job 中暴露。
   - **切勿把私钥配到 Variables**：Variables 是明文。若希望更强隔离，也可把 Secret 放到 `release` Environment（限制只允许 `v*` tag 并开启 Required reviewers），同时在 `build.yml` 的 `sign` job 加上 `environment: { name: release, deployment: false }`。
4. **密钥必须长期保持不变**：已安装应用只认内嵌公钥，换私钥意味着所有老用户必须手动下载重装。请立即把私钥备份到密码管理器，然后删除本机临时私钥文件。

### Apple Developer ID 签名与公证（可选，推荐正式分发配置）

不配时 macOS 包为 ad-hoc 签名（演练/自用可从「右键 → 打开」运行）；配置完整后 CI 会自动导入临时钥匙串，对 `.app` 和 DMG 开启强化运行时签名、公证（`notarytool --wait`）、贴票（`stapler`）并用 `spctl` 验证，然后才生成更新 ZIP。

| 类型 | 名称 | 内容 |
| --- | --- | --- |
| Secret | `APPLE_CERTIFICATE` | 含私钥的 Developer ID Application 证书 `.p12` 文件的 Base64 |
| Secret | `APPLE_CERTIFICATE_PASSWORD` | `.p12` 导出密码 |
| Secret | `APPLE_API_KEY_P8` | App Store Connect 团队 API 密钥 `.p8` 文件的 Base64（用于公证） |
| Variable | `APPLE_SIGNING_IDENTITY` | 证书完整名称（如 `Developer ID Application: Name (TEAMID)`） |
| Variable | `APPLE_API_KEY` | App Store Connect API Key ID |
| Variable | `APPLE_API_ISSUER` | App Store Connect Issuer ID |

也可以不用 App Store Connect API Key，改用 `APPLE_ID` + `APPLE_PASSWORD`（App 专用密码，Secret）+ `APPLE_TEAM_ID`（Variable）做公证；两组公证凭据任一配齐即可。注意：GitHub 网页上配的 Variables/Secrets **不会自动变成 shell 环境变量**，`build.yml` 已通过 `vars.*` / `secrets.*` 在 `env:` 中显式映射给 `scripts/package_macos.sh`。

Windows 安装包与 exe 暂未配置 Authenticode 代码签名证书（SmartScreen 首次会提示，用户选择「仍要运行」），不影响应用内 Ed25519 更新签名校验。

### 发版步骤

```bash
# 1. 修改 Cargo.toml 的 version（例如 0.2.0），提交到 main 并推送
# 2. 在 main 上打与 version 一致的标签并推送（标签指向的提交必须在 origin/main 上）
git tag -a v0.2.0 -m "Lumen v0.2.0"
git push origin v0.2.0
```

若打包脚本临时出问题但尚未公开草稿，可在 Actions 页面手动运行 `Build and Release Lumen` 并填 `retry_tag: v0.2.0` 重试；正式发布前建议先在 main 手动运行一次留空 `retry_tag` 的演练构建。

### 本地打包

```bash
# macOS（默认 ad-hoc，或先 export SIGN_IDENTITY="Developer ID Application: ..."）
cargo build --release --locked --target aarch64-apple-darwin
bash scripts/package_macos.sh aarch64-apple-darwin

# Windows（需 NSIS makensis 与 Python，在 PowerShell 执行；输出 NSIS 安装包 + 便携 ZIP）
cargo build --release --locked --target x86_64-pc-windows-msvc
./scripts/package_windows.ps1 -Target x86_64-pc-windows-msvc

# Linux（先在 manylinux_2_28 容器中以 glibc 2.28 基线编译，再出 AppImage 与 deb）
cargo fetch --locked --target x86_64-unknown-linux-gnu
bash scripts/linux/baseline.sh x86_64-unknown-linux-gnu cargo build --release --locked --offline --target x86_64-unknown-linux-gnu
bash scripts/package_linux.sh x86_64-unknown-linux-gnu
```

logo 源文件位于 `assets/lumen-logo.png`；macOS `.icns` 由 `sips`/`iconutil`（备选 `scripts/png_to_icns.py`）生成，Windows `Lumen.ico` 由 `scripts/png_to_ico.py` 生成。

## 📚 参考文档

- [开发规范与 CPUI 版本红线](AGENTS.md)
- [CPUI 0.2.0 API 速查索引](docs/cpui/API_INDEX.md)
- 同步本地 CPUI 0.2.0 文档缓存：`python3 scripts/sync_cpui_docs.py`

## 🗺️ 后续方向

- 在真实 Windows 环境完成窗口、字体、凭据存储与打包验证。
- 持续扩展各服务商最新响应格式、错误提示与通道能力声明。
- 进一步完善无限画布的编辑体验与复杂项目工作流。

## 🤝 贡献

欢迎提交 Issue 与 Pull Request。参与前请先阅读 [`AGENTS.md`](AGENTS.md)，重点关注 CPUI 0.2.0 版本红线、原生窗口与删除二次确认规范，以及深色视觉令牌一致性；提交 PR 前请运行「开发校验」中的全部命令，并附上平台与界面截图。

## 📄 许可证

本项目采用 [Apache License 2.0](LICENSE) 开源。第三方依赖许可参见 `docs/cpui/LICENSE` 与 `vendor/owned_ttf_parser/LICENSE`。
