# Releasing BlinkView · 发版检查清单

Use one stable release per version. The tag identifies the source, and the release holds the Windows downloads. Keep drafts private until the downloads have been verified.

每个正式版本只发布一次。用标签固定源码，在 GitHub Release 提供 Windows 下载。附件校验完成后再发布草稿。

## Before publishing · 发布前

1. Update `Cargo.toml`, `Cargo.lock` and the [changelog](../CHANGELOG.md). Keep English and Chinese guides in sync. Run the [Windows checks](../BUILD.md).
2. Tag the reviewed commit as `vX.Y.Z`. Use an annotated tag matching the package version. Wait for both jobs in [CI](../.github/workflows/ci.yml) to pass on that tag.
3. Download `BlinkView-windows-x64` from that run. Check both hashes against the manifest and compare with an independent build of the same commit.

| Asset · 附件 | Purpose · 用途 |
|---|---|
| `BlinkView-vX.Y.Z-win-x64-Setup.exe` | Windows installer · 安装版 |
| `BlinkView-vX.Y.Z-win-x64.zip` | Portable edition · 便携版 |
| `SHA256SUMS.txt` | SHA-256 of both downloads · 两个下载包的校验值 |

同步更新版本号、锁文件、双语更新记录和使用说明。完成本地测试后，给审核过的提交打带注释的标签。确认该标签的两项 CI 检查都通过，再从同一次构建下载上表中的三个文件。用校验清单和独立构建分别核对两个下载包。

## Release and verify · 发布与复核

- Title the draft `BlinkView vX.Y.Z`. Explain changes, upgrade steps, supported Windows edition and signing status in English and Simplified Chinese. Attach only the three verified files. GitHub supplies the source archives.
- Download the draft attachments and check them again. Publish the stable release as **Latest**. Keep experiments and intermediate builds in CI. If a published binary needs a fix, increment the patch version and leave the published files and tag intact.
- Check the [Pages workflow](../.github/workflows/pages.yml), the [latest release](https://github.com/ccccccmd/BlinkView/releases/latest) and both [website languages](website.md). From a signed-out browser, download both packages and verify their hashes.

草稿标题统一为 `BlinkView vX.Y.Z`。中英文说明写清改动、升级步骤、支持的系统和签名状态。附件只放上表三项，源码归档由 GitHub 自动提供。从草稿重新下载并校验，再将正式版设为 **Latest**。测试构建留在 CI。已发布的文件如需修正，递增补丁版本，保留原文件和标签。检查 Pages 部署及中英文下载入口，用未登录的浏览器下载并复核校验值。
