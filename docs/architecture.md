# Architecture · 架构与设计约束

BlinkView opens local images in a single native Windows window. Keep the first image independent of folder size, put user input ahead of background work, and make memory costs visible.

BlinkView 用一个 Windows 原生窗口打开本地图片。首图不等目录枚举，用户操作优先于后台任务，内存按字节计算。

## From path to pixels · 从路径到画面

1. [Window](../src/window.rs) and [application state](../src/app/mod.rs) own the message loop, selection, transforms and controls. [Language selection](../src/language.rs) chooses one of two static strings. Starting the app does not load a translation file.
2. [Jobs](../src/jobs.rs) send work to the decoders. Workers return results to the window with request tickets. A delayed decode cannot replace a newer selection. A damaged image leaves the window responsive.
3. [Album](../src/album.rs) lists the current folder or sorts an explicit selection after the initial draw. Keep the first selected path visible while sorting. Stop at the first and last file.
4. [Codec selection](../src/codec.rs) routes JPEG to [libjpeg-turbo](../codec/jpeg.c), WebP to [libwebp](../src/webp.rs) and supported system formats to Windows Imaging Component. Decode at a useful scale before requesting detail for the visible area.
5. [Painting](../src/paint.rs) uses GDI by default. [Direct2D](../src/paint/d2d.rs) is optional. Preserve the image under the pointer when zooming. A completed rotation changes the display, never the source bytes.

窗口线程持有选图、缩放和布局状态。工作线程解码后把任务编号和结果交回窗口。迟到的结果不能覆盖较新的选择。第一张图提交绘制后再整理相邻文件。JPEG、WebP 分别使用 libjpeg-turbo 和 libwebp，其他兼容格式交给系统。默认使用 GDI，也可以切换到 Direct2D。

## Memory · 内存

[Cache](../src/cache.rs) counts pixel bytes. Neighboring frames and the previous reading region share 16 MiB. Visible thumbnails have a separate 4 MiB allowance. The current frame, active tile, temporary decoder storage and graphics resources are outside these budgets. A large progressive JPEG can require a substantial coefficient buffer. See [measurements](performance.md).

相邻帧和上一次阅读区域共用 16 MiB，缩略图另有 4 MiB。这个预算只覆盖可淘汰的像素缓存。当前帧、正在显示的局部区域、解码缓冲和图形资源另算。渐进式 JPEG 的系数缓冲会抬高峰值。

## Local preferences · 本地设置

The first image request starts before [preferences](../src/preferences.rs) load. A missing, malformed or oversized file falls back to built-in defaults. The [settings panel](../src/app/settings.rs) uses the viewer's existing drawing code and keeps edits in memory until Save replaces the settings file. Only the four options are persisted. A command-line language switch takes precedence at startup.

首图解码先启动，窗口线程随后读取设置。文件缺失、损坏或超过 256 字节时使用默认值。设置面板复用现有绘制逻辑，编辑时只修改内存里的草稿，保存时用临时文件替换原配置。命令行指定的语言优先于已保存的语言。

## Interaction contract · 交互验收

| Scenario · 场景 | Expected behavior · 验收结果 |
| --- | --- |
| Open · 启动 | Show the requested file on a dark canvas. Keep small images at native size. 先看选中的图片，小图默认不放大。 |
| Navigation · 翻图 | From item 1, go forward 50 and back 3. Finish on item 48, with matching pixels, title and copy target. 第 48 张的画面、标题、复制对象一致。 |
| Filmstrip · 胶片条 | G toggles the filmstrip. Only request visible thumbnails. Share the main selection. 按需显示缩略图，主图和选中框同步。 |
| Reading · 阅读 | W fits the width. Home and End reach the first and last line. The wheel stops at the edge. Keep text visible when toggling the map. 适宽从顶部开始，底部不跳图，收起导览后仍能看到末行。 |
| Settings · 设置 | S opens settings. Esc cancels the draft. Save persists four options. 保存后立即生效，重启仍保留，按 Esc 放弃未保存的改动。 |
| Exit · 退出 | Close while a large image loads. A failed decode must allow navigation and closing. 加载中可以关闭，坏图出现后仍能翻图。 |
| Files · 文件 | Do not edit, index or upload originals. Only Windows Settings may change defaults. 只读原图，不建图库，不上传图片。默认应用由用户在 Windows 里选择。 |

The viewer has no embedded browser or background service. The [website](website.md) and installer are separate build targets. Animation playback, RAW processing, photo editing and library management are outside this release.

程序不嵌浏览器，不常驻后台。官网和安装包独立构建。本版不包含动图播放、RAW 处理、编辑和图库管理。
