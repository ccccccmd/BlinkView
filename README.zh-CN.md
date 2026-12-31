<p align="center"><img src="assets/logo.svg" width="72" height="72" alt=""></p>
<h1 align="center">BlinkView</h1>
<p align="center">用 Rust 开发的轻量 Windows 图片查看器，原生支持 x64 和 ARM64。</p>
<p align="center">
  <a href="README.md" lang="en">English</a> ·
  <a href="https://ccccccmd.github.io/BlinkView/zh-CN/">官网</a> ·
  <a href="https://github.com/ccccccmd/BlinkView/releases/latest">下载最新版</a> ·
  <a href="https://github.com/ccccccmd/BlinkView/actions/workflows/ci.yml">持续集成</a> ·
  <a href="BUILD.md">构建</a> ·
  <a href="LICENSE">Apache 2.0</a>
</p>
<p align="center"><sub>已在 Windows 11 x64 和 ARM64 上实测。Windows 10 x64 需 1607 或更高版本，尚未实测。</sub></p>

![BlinkView 显示暮色下的雪峰与倒影](site/media/summit-zh.webp)

<!-- guide -->
BlinkView 先显示你打开的照片，再读取同一文件夹里的其他图片。加载时仍然可以翻图，连续按键时以最后选中的图片为准。程序离线运行，保留原图，关窗即退出。

## 安装或直接运行

- 升级前请关闭 BlinkView，选择原来的安装范围和目录。便携版请解压到新文件夹。
- 在「设置 → 系统 → 系统信息」查看系统类型。英特尔和 AMD 电脑选 `win-x64`，搭载 ARM 处理器的 Windows 11 电脑选 `win-arm64`。
- 运行文件名以 `-Setup.exe` 结尾的安装包。默认只为当前用户安装，目录为 `%LOCALAPPDATA%\Programs\BlinkView`。为所有用户安装时，默认目录为 `%ProgramFiles%\BlinkView`，需要管理员权限。两种方式都可以自选目录。
- 右键单张图片。在 Windows 10 上选「用 BlinkView 打开」，在 Windows 11 上选「显示更多选项 → 用 BlinkView 打开」。这不会更改默认看图器。
- 也可以从开始菜单或「打开方式」启动，桌面快捷方式可选。要设为默认看图器，请进入 Windows「设置 → 应用 → 默认应用」，找到 BlinkView 并选择图片格式。卸载时，在 Windows 10 的「应用和功能」或 Windows 11 的「已安装的应用」里找到 BlinkView。
- 便携版解压后直接运行 `BlinkView.exe`，不会注册文件关联。
- 安装包和程序目前没有数字签名。运行前请核对发布时提供的 SHA-256 校验值。

## 免责声明

BlinkView 由 AI 主导开发，按现状提供，不作任何明示或默示的担保。请妥善备份重要图片。

除适用法律另有规定或另有书面约定外，作者和贡献者不对因使用或无法使用 BlinkView 造成的损失承担责任，包括文件损坏、数据丢失和工作中断。

## 看图与翻页

把照片拖进窗口，或拖到 `BlinkView.exe` 上。打开一张图，可以接着翻看同一文件夹的照片。一次拖入多张，只在所选图片之间切换。程序先显示选中的第一张，文件名里的数字按大小排序。首尾不循环，子目录里的图片不会混进来。

| 操作 | 快捷键 |
| --- | --- |
| 打开、重新加载、查看快捷键 | Ctrl + O、F5、F1 |
| 上一张、下一张 | ←、→ 或空格 |
| 显示或隐藏胶片条 | G。在胶片条上滚动滚轮，点缩略图跳转 |
| 适应窗口、原始像素 | 0、1，或双击画布切换 |
| 缩放和平移 | 滚轮围绕鼠标缩放，按住左键拖动 |
| 长图适宽阅读 | W。滚轮上下阅读，Ctrl + 滚轮缩放 |
| 长图翻页、跳首尾 | PgUp、PgDn、Home、End |
| 图片信息或长图导航 | I。窗口较宽时，可以拖动右侧选框定位 |
| 顺时针旋转、切换锐利像素 | R、P |
| 按当前方向复制原尺寸图像 | Ctrl + C |
| 切换简体中文和英文 | Ctrl + L，当前会话有效 |
| 打开设置 | S 或 Ctrl + 逗号 |
| 切换全屏 | F 或 F11 |
| 退出帮助、退出全屏、关闭 | 依次按 Esc。Ctrl + W 直接关闭 |

右键选择「设置」，可以切换界面语言、让工具栏始终显示，或在放大时保留锐利的像素边缘。滚轮默认缩放，也可以改为翻图。改为翻图后，Ctrl + 滚轮仍能缩放，按 W 适宽后仍可滚动阅读长图。硬件加速在右键菜单中切换，默认使用 GDI。

按 Tab 和方向键选择选项，点「保存」生效，按 Esc 取消。安装版和便携版共用 `%LOCALAPPDATA%\BlinkView\settings-v1.ini`。只有保存时才写入这个文件，里面只有这四项设置，没有图片路径。

## 支持格式与限制

直接支持 JPEG、PNG、BMP 和 WebP。HEIC、HEIF 和 AVIF 取决于 Windows 上已安装的解码器。动图只显示第一帧。程序不编辑原图，不建图库，也不上传图片。

滚轮放大一格时，BlinkView 可以复用打开 JPEG 时保留的细节。x64 和 ARM64 版都支持分块解码大型渐进式 JPEG，降低峰值内存占用。

相邻照片和缩略图共用 20 MiB 缓存。当前画面、可见细节、解码缓冲和图形资源另计。超出预算的缩略图可能留空，仍可点击打开。

程序会拒绝超出上限的请求。静态 WebP 上限为 2800 万像素，动态 WebP 首帧为 800 万像素。复制上限为 33,554,432 像素。其他解码器另有限制。
<!-- /guide -->

## 开发资料

[构建与打包](BUILD.md) · [架构](docs/architecture.md) · [测试与基准](bench/README.md) · [性能实测](docs/performance.md)

[官网开发](docs/website.md) · [发版检查清单](docs/releasing.md)

[参与开发](CONTRIBUTING.md) · [安全反馈](SECURITY.md) · [更新记录](CHANGELOG.md) · [第三方组件](THIRD-PARTY.md)

项目采用 [Apache 2.0](LICENSE) 许可证。This software is based in part on the work of the Independent JPEG Group.
