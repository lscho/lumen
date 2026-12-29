# 发版步骤

```bash
# 1. 修改 Cargo.toml 的 version（例如 0.2.0），提交到 main 并推送
# 2. 在 main 上打与 version 一致的标签并推送（标签指向的提交必须在 origin/main 上）
git tag -a v0.2.0 -m "Lumen v0.2.0"
git push origin v0.2.0
```

若打包脚本临时出问题但尚未公开草稿，可在 Actions 页面手动运行 `Build and Release Lumen` 并填 `retry_tag: v0.2.0` 重试；正式发布前建议先在 main 手动运行一次留空 `retry_tag` 的演练构建。

相关：[CI 流程与 Release 资产](ci-and-assets.md) · [更新签名密钥](../updates/signing-key.md) · [Apple Developer ID 签名与公证](apple-signing.md)

返回：[文档索引](../README.md)
