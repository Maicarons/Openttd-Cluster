---
title: Downloads
description: Direct download entry points for OTC packages and source archives.
---

# Downloads

This is the public download page for OpenTTD Cluster. Release assets appear here automatically when GitHub Releases contains packaged binaries.

Use the release build when you want to run a server or patched JGRPP client. Use the source archive when you want to inspect, build, or rebase the integration locally.

Direct release history: [github.com/Maicarons/Openttd-Cluster/releases](https://github.com/Maicarons/Openttd-Cluster/releases)

<ReleaseDownloads
  repo="Maicarons/Openttd-Cluster"
  branch="main"
  heading="Latest release"
  loading-text="Loading the latest release metadata..."
  missing-release-text="No release has been published yet. You can still download the source archive below."
  error-text="Could not load release metadata."
  no-assets-text="This release has no attached assets."
  source-heading="Source archive"
  source-description="Use these links when you want the current repository snapshot."
  source-zip-label="Source zip"
  source-tar-label="Source tar.gz"
/>

## How to use this page

- If a release has been published, the attached assets appear above as direct download buttons.
- If there is no release yet, use the source archive links or build from the repository.
- Prefer the newest release for normal use. Source archives follow the repository branch and may include work that has not been packaged yet.
- Maintainers should keep release asset names stable so this page remains a one-click entry point.
