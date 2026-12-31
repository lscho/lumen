# 贡献指南

欢迎提交 Issue 与 Pull Request。参与前请先阅读 [`AGENTS.md`](../AGENTS.md)，重点关注：

- **CPUI 0.2.0 版本红线**：项目锁定 0.2.0，勿照搬 0.4.x 文档；本地缓存位于 `docs/cpui/`（由 `python3 scripts/sync_cpui_docs.py` 生成，不纳入 git）。
- **原生窗口与删除二次确认规范**：所有弹窗使用系统原生独立窗口，所有删除必须经原生「确认删除」窗口二次确认。详见 [原生窗口与窗口生命周期](design/native-windows.md)。
- **视觉令牌一致性**：颜色一律通过 `src/theme.rs` 的 `c().xxx` 读取（深 / 浅色自动切换），不在视图里写死色值。详见 [视觉令牌](design/visual-tokens.md)。

提交 PR 前请运行 [开发校验](getting-started/verification.md) 中的全部校验命令，并附上平台与界面截图。

返回：[文档索引](README.md)
