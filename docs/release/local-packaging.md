# 本地打包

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

logo 源文件位于 `assets/lumen-logo.png`（应用内与 Windows 使用原图）；macOS `.icns` 先由 `scripts/make_macos_icon.py` 将深色卡片满画布延展为不透明背景（避免系统默认底板形成白圈），再由 `sips`/`iconutil`（备选 `scripts/png_to_icns.py`）生成；Windows `Lumen.ico` 由 `scripts/png_to_ico.py` 生成。

macOS DMG 由 `scripts/create_macos_dmg.sh` 生成：包含 `Lumen.app`、指向 `/Applications` 的 `Applications` 快捷方式、`scripts/make_dmg_background.swift` 绘制的 Retina 安装引导背景，以及经 Finder 写入的 `.DS_Store` 窗口布局（图标大小与左右摆放位置），供用户直接拖入「应用程序」完成安装。

相关：[发版步骤](release-steps.md) · [Apple Developer ID 签名与公证](apple-signing.md)

返回：[文档索引](../README.md)
