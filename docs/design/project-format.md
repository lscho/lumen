# 可移植的自包含项目格式

画布项目以 `project.json` + 相对路径 `assets/` 目录落盘，保存节点、生成参数、缩放与平移状态；导入时在原位置打开，不复制也不移动文件，导出项目副本时同样保持资源相对路径。项目包不含 API Key，并兼容旧版单文件 JSON 项目。

相关：[无限画布与项目](../features/canvas.md) · [本地数据与隐私](../features/local-data.md)

返回：[文档索引](../README.md)
