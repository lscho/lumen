# 自动更新与签名密钥（`UPDATE_PRIVATE_KEY`）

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

相关：[应用内更新](in-app-update.md) · [Apple Developer ID 签名与公证](../release/apple-signing.md)

返回：[文档索引](../README.md)
