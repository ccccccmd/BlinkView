# Releasing BlinkView · 发版检查清单

One annotated tag, one stable release. Only the tag build creates a draft. The publish workflow checks and promotes that draft without rebuilding the downloads.

每个正式版本对应一个带注释的标签。只有推送标签才会自动建草稿。发布时再次核对草稿，沿用同一批附件。

| Asset · 附件 | Purpose · 用途 |
|---|---|
| `BlinkView-vX.Y.Z-win-x64-Setup.exe` | Windows installer · 安装版 |
| `BlinkView-vX.Y.Z-win-x64.zip` | Portable edition · 便携版 |
| `SHA256SUMS.txt` | SHA-256 of both downloads · 两个下载包的校验值 |

## Prepare · 准备

1. Update `Cargo.toml`, `Cargo.lock`, both guides and the [changelog](../CHANGELOG.md). The entire `## X.Y.Z` section becomes the bilingual release notes. Include highlights, upgrade instructions, Windows support and signing status.
2. Run the [Windows checks](../BUILD.md) in a clean build directory. Check both site languages. Push the reviewed commit to `main` and wait for [CI](../.github/workflows/ci.yml).
3. Tag that commit with `git tag -a vX.Y.Z -m "BlinkView vX.Y.Z"`. Push only that tag. Wait for both checks and **Create release draft**. Keep `main` on the tagged commit until publication.

同步包版本、锁文件、中英文指南和更新记录。对应版本小节直接用作双语发布说明，写清变化、升级步骤、系统要求和签名状态。完成独立构建和官网检查，再推送主分支。主分支 CI 通过后打带注释的标签，只推本次标签。标签下的两项检查通过后，Actions 从同一次运行取附件并建立草稿。发布前保持主分支和标签指向同一提交。

## Verify and publish · 核验与发布

1. Download all three draft assets. Verify the two packages against the manifest and compare all three files byte for byte with the independent build. Review both languages in the draft.
2. Compute the digest of the **local manifest** with `(Get-FileHash dist/SHA256SUMS.txt -Algorithm SHA256).Hash.ToLowerInvariant()`. Preserve its original line endings.
3. In **Actions → Publish release → Run workflow**, select `main`. Enter the tag and the local manifest digest. The [workflow](../.github/workflows/publish.yml) checks the source, notes and downloaded bytes before marking the draft **Latest**. It calls [Pages](../.github/workflows/pages.yml) directly.
4. Check the [latest release](https://github.com/ccccccmd/BlinkView/releases/latest), then download both files from the [English and Chinese pages](website.md) while signed out. Recheck the hashes. If only deployment failed, rerun Pages. For a published binary fix, increment the patch version and leave published files and tags intact.

下载草稿的三份附件，核对两个包的校验值，再逐字节对比独立构建的三份文件。检查双语说明。用上面的命令计算本地校验清单本身的 SHA-256，保留原始换行。在主分支运行 **Publish release**，输入标签和本地清单摘要。工作流复核后将草稿设为最新版，并直接调用 Pages。退出登录检查两个语言的下载入口，重新下载并核对哈希。只有部署失败时单独重跑 Pages。已公开的安装包如需修正，递增补丁版本，保留原附件和标签。
