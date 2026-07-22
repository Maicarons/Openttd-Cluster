---
title: 下载
description: OTC 发布包和源码压缩包的直接入口。
---

# 下载

这是 OpenTTD Cluster 的公开下载页。只要 GitHub Releases 里有已经发布的二进制资产，这一页就会自动显示对应的下载按钮。

如果你只是想运行服务器或使用打过补丁的 JGRPP 客户端，优先下载发布包。如果你想查看源码、自行构建，或把 OTC 补丁重放到更新的 JGRPP 上游版本，就使用下面的源码压缩包。

GitHub Releases 直达页：[github.com/Maicarons/Openttd-Cluster/releases](https://github.com/Maicarons/Openttd-Cluster/releases)

<ReleaseDownloads
  repo="Maicarons/Openttd-Cluster"
  branch="main"
  heading="最新发布"
  loading-text="正在加载最新发布信息..."
  missing-release-text="目前还没有发布版本。你仍然可以先下载下面的源码压缩包。"
  error-text="无法加载发布信息。"
  no-assets-text="这个发布没有附带任何资产。"
  source-heading="源码压缩包"
  source-description="如果你想拿到当前仓库快照，可以直接下载这里。"
  source-zip-label="源码 zip"
  source-tar-label="源码 tar.gz"
/>

## 怎么用这一页

- 如果已经发布了版本，附件会直接显示在上面，点一下就能下载。
- 如果还没有发布版本，可以先下载源码压缩包，或者直接从仓库自行构建。
- 正常使用优先选最新发布版。源码压缩包跟随仓库分支，可能包含还没有正式打包发布的内容。
- 维护者应尽量保持发布资产文件名稳定，这样这一页就能一直作为统一下载入口。
