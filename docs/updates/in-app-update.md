# 应用内更新

Lumen 内置了与 Winc 相同思路的更新器（Sparkle 兼容 appcast 格式 + Ed25519 签名），在「设置 → 关于 → 软件更新」中管理。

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

相关：[更新签名密钥](signing-key.md) · [CI 流程与发布资产](../release/ci-and-assets.md)

返回：[文档索引](../README.md)
