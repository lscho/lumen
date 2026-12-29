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

logo 源文件位于 `assets/lumen-logo.png`；macOS `.icns` 由 `sips`/`iconutil`（备选 `scripts/png_to_icns.py`）生成，Windows `Lumen.ico` 由 `scripts/png_to_ico.py` 生成。

相关：[发版步骤](release-steps.md) · [Apple Developer ID 签名与公证](apple-signing.md)

返回：[文档索引](../README.md)
