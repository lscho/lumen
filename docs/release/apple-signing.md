# Apple Developer ID 签名与公证

可选，推荐正式分发配置。不配时 macOS 包为 ad-hoc 签名（演练/自用可从「右键 → 打开」运行）；配置完整后 CI 会自动导入临时钥匙串，对 `.app` 和 DMG 开启强化运行时签名、公证（`notarytool --wait`）、贴票（`stapler`）并用 `spctl` 验证，然后才生成更新 ZIP。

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

相关：[CI 流程与 Release 资产](ci-and-assets.md) · [本地打包](local-packaging.md)

返回：[文档索引](../README.md)
