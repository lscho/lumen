# CI 流程与 Release 资产

工作流：`.github/workflows/build.yml`（架构与密钥管理参考 Winc）。

只有**推送标签**会自动触发本工作流；推送 `main`、提交 PR 均不会触发 GitHub Actions（日常质量检查请在本地运行 `cargo fmt --all -- --check`、`cargo check --locked`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings`）。

| 触发方式 | 行为 |
| --- | --- |
| 推送 `main` / 提交 PR | **不触发**任何工作流 |
| 推送 `vX.Y.Z` 或 `vX.Y.Z-beta.N` 标签 | 强校验标签版本 == `Cargo.toml` `version` 且提交在 `main` 历史中，先运行质量门禁（`fmt`、编译、`cargo test`、Clippy、Node 签名测试与 Node→Rust 跨语言验签）→ 四平台构建打包 → 干净环境用 `UPDATE_PRIVATE_KEY` 统一签名并核对与 `release/updates.pub` 匹配 → 生成 `SHA256SUMS` → **先创建草稿 Release 上传核对，确认 13 个资产齐全后再转公开**（含 `-` 的版本标为 prerelease）。已公开的同名 Release 拒绝覆盖 |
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

相关：[更新签名密钥](../updates/signing-key.md) · [发版步骤](release-steps.md)

返回：[文档索引](../README.md)
