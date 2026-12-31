# Website · 官网

[English](https://ccccccmd.github.io/BlinkView/) · [简体中文](https://ccccccmd.github.io/BlinkView/zh-CN/)

The site has seven pages per language. English starts at the project root and Simplified Chinese at `zh-CN/`. The home page links to downloads, features, benchmarks, shortcuts, common questions and release notes. There are no runtime dependencies, analytics scripts or third-party font requests.

英文版从项目根目录开始，简体中文版位于 `zh-CN/`。每种语言都包含首页、下载中心、看图功能、性能实测、使用指南、常见问题和更新记录。页面不依赖前端框架，不加载外部字体或统计脚本。

## Preview · 预览

Use Python 3.11 or later. The default build links to the repository until a complete release is available. The browser tests also need Node.js and Chromium.

使用 Python 3.11 或以上版本。默认构建提供源码入口。浏览器测试另需 Node.js 和 Chromium。

~~~powershell
python site/test_build.py
python site/build.py --repository ccccccmd/BlinkView --out dist/site
npm ci --ignore-scripts --prefix scripts
node scripts/node_modules/playwright-core/cli.js install chromium
node scripts/check-site.cjs dist/site
~~~

Open `dist/site/index.html` or `dist/site/zh-CN/index.html`. To test the packaged downloads locally, first run the [Windows build](../BUILD.md) and add `--local` to the site build command. Never publish a local build to Pages. The relative links in that mode point outside the site folder.

本地可直接打开上述两个 HTML 文件。若要试用本地下载按钮，先完成 [Windows 构建](../BUILD.md)，再给官网构建命令加上 `--local`。这种模式使用上级目录的包，只用于本地测试。

## Search and language links · 搜索与语言切换

Use `--site-url` for an HTTPS deployment. This enables canonical directory URLs, English and Chinese alternates, an English fallback, JSON-LD, social previews and `sitemap.xml`. Leave it out for a file preview. Run the audit against the same base URL after building.

指定 `--site-url` 后，构建会生成正式网址、双向语言链接、英文默认页、结构化数据、分享预览和站点地图。本地双击预览时省略这个参数。部署前用相同的项目网址检查生成结果。

~~~powershell
$url = "https://ccccccmd.github.io/BlinkView/"
python site/build.py --repository ccccccmd/BlinkView --site-url $url --out dist/site
python site/check_seo.py dist/site --site-url $url
~~~

To verify a [Search Console URL prefix](https://support.google.com/webmasters/answer/34592), set the optional GitHub Actions repository variable `GOOGLE_SITE_VERIFICATION` to the HTML tag's `content` value. Pages adds it to the English root only. Keep it in place after verification. Submit `sitemap.xml` relative to the project root. The project cannot serve a host-level `robots.txt`.

在 Search Console 添加完整项目网址作为「网址前缀」。将 HTML 验证标记的 `content` 值填入 Actions 仓库变量 `GOOGLE_SITE_VERIFICATION`。只有英文根页会输出该标记，验证后也要保留。通过验证后，在对应资源中提交 `sitemap.xml`。项目子目录无法设置站点根目录的 `robots.txt`。

## GitHub Pages

The Pages workflow only runs for a public repository. In a private repository, CI builds and tests the site without deploying it. Use the local preview above.

Pages 仅在公开仓库中运行。仓库为私有时，CI 构建并检查网站，跳过部署。预览请用上面的本地命令。

1. In **Settings → Pages → Build and deployment**, select **GitHub Actions**. Run the [Pages workflow](../.github/workflows/pages.yml) manually once, or push a website change to `main`.
2. The build selects the highest complete stable `vX.Y.Z` version among the latest 50 releases. The installer, portable ZIP and SHA-256 manifest must all be uploaded and nonempty. A missing file leaves the previous complete release in place.
3. The workflow uploads only `dist/site` to Pages. A separate job deploys it. A published, edited or removed release refreshes the links. When adding assets after a release has been published, run Pages again.
4. Tag [CI](../.github/workflows/ci.yml) creates a draft once both native builds, the site and the performance jobs pass. A push that changes the app version keeps the existing site live until the matching downloads are public. [Publish release](../.github/workflows/publish.yml) calls Pages directly and checks both languages for the new tag. See the [release checklist](releasing.md).

在仓库「设置 → Pages」里将来源选为 GitHub Actions，手动运行一次 Pages 工作流，或向 `main` 推送网站改动。官网从最近 50 个发行版中选取版本号最高、两个架构的安装包、便携包和校验文件均已上传的正式版。新版本缺少文件时，继续提供上一份完整下载。草稿和预发布不进入官网。主分支提前更新版本号时，官网继续保留原页面。标签构建通过后由 CI 创建草稿，发布工作流会直接调用 Pages 并核对两种语言的版本。发布步骤见[发版检查清单](releasing.md)。

## Motion · 动效

The website uses motion styles, an entrance script and a counter from [taste-skill 2.5.1](https://github.com/Leonxlnx/taste-skill/tree/f6b76575f949707b4e3c37cd86cb44b0b98643e8/assets). The files in `site/assets` retain their [MIT license](../site/assets/LICENSE.txt). Only the website loads them. The viewer and installer do not include them.

首屏入场、悬停反馈和数字滚动使用以上 MIT 许可文件。系统开启减少动态效果时，页面直接显示最终状态。离线双击普通构建的 HTML 文件仍可切图、放大和切换图表，完整入场效果需要通过 HTTP 预览。

The three landscapes advance every three seconds. Select the current thumbnail to pause or resume. Pick another thumbnail, swipe or use the arrow keys to change images and reset the interval. The timer stops when the banner scrolls out of view or the tab is hidden. With reduced motion enabled, the slideshow starts paused and switches without fading.

首页三张风景图每 3 秒切换一次。点击当前缩略图可暂停或继续。点击其他缩略图、左右滑动或按方向键切图后，轮播重新计时。离开首屏或切到其他标签页时，轮播暂停。系统开启“减少动态效果”时，默认暂停轮播，切图时关闭渐变。

## Site content · 页面内容

Edit `site/en.json` and `site/zh.json` together. Add each release summary to `revisions` in both languages. The shortcut table comes from the two README guides. The benchmark table in `site/build.py` corresponds to [the documented measurements](performance.md). Keep the tested version next to those numbers. The release tag shown on the download button can advance independently.

同步维护中英文文案与 `revisions` 中的版本摘要。快捷键表取自中英文 README。性能区标注的是[实测版本](performance.md)，与最新下载版本分开更新。

The three landscape backdrops and the mountain lake in the viewer were generated for BlinkView. The other screenshots were captured in the native viewer. The filmstrip includes [Unsplash](https://unsplash.com/license) photos, including [the lake](https://images.unsplash.com/photo-1470770841072-f978cf4d019e). The reading example uses Barry Marsh's [Road 624](https://commons.wikimedia.org/wiki/File:624_Road,_Westfjords,_Iceland_(48802800941).jpg) and [Westfjords](https://commons.wikimedia.org/wiki/File:Stunning_Westfjords,_Iceland_(48816583203).jpg). The images remain subject to their respective terms.

首页三张风景图和看图窗口里的雪山湖景由 AI 生成。查看器画面来自程序实机截图。胶片条使用 Unsplash 照片，阅读示例中的冰岛照片由 Barry Marsh 拍摄。照片沿用各自的使用条款。
