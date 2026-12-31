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

[PNG detection](../src/header.rs) uses the file signature. The header reader uses 8 KiB. For PNGs up to 128 KiB, WIC can borrow the complete file during decoding. Larger files use a file stream. If direct PNG initialization fails, fall back to normal WIC discovery.

按文件签名识别 PNG。文件头读取缓冲为 8 KiB。PNG 不超过 128 KiB 时，WIC 在解码期间直接复用文件内容，较大的文件使用文件流。直接初始化 PNG 解码器失败时，交由 WIC 自动选择。

[Wheel input](../src/app/input.rs) applies each zoom at its cursor position. One posted message requests missing detail for the last queued view. The first request runs immediately. For motion less than 80 ms apart, the next request uses a 12 ms timer. Keep a pending tile when it already covers the viewport. Releasing the drag or losing capture requests the final region. Skip invalidation if a pan stops at an edge.

缩放时按顺序应用每次滚轮输入的鼠标位置，合并已排队的解码请求。首次需要补细节时立即发起解码，间隔小于 80 ms 的连续请求使用 12 ms 定时器。已有请求覆盖当前视口时继续使用它。松开鼠标或失去捕获后立即请求最终区域，拖到边界后位置不变就不重绘。

On entering fit width, GDI can draw the navigation panel while the worker decodes the first tile. [First-page decoding](../src/codec.rs) keeps the full scaler grid for an upright PNG but copies only the visible rows and about a quarter page below them. Later tiles retain the usual half-page margin. A shorter first tile can require the next decode sooner.

进入适宽模式时，GDI 可以在首屏解码期间绘制导航栏。对方向正常、符合尺寸限制的长 PNG，保持原有缩放比例，只复制可见区域和下方约四分之一屏，后续区域按原策略预留约半屏。首次向下滚动时可能更早请求下一段。

[Horizontal scaling](../src/raster/plan.rs) precomputes four-pixel groups when AVX2 is available and each group fits into eight consecutive source pixels. The [SSE2 path](../src/raster/horizontal.rs) and scalar tail use the same weights and rounding. Only known opaque WIC formats skip checkerboard compositing.

支持 AVX2 时，横向缩放预先计算每组四个输出像素在相邻八个源像素中的位置。其余情况使用 SSE2 或逐像素计算。各条路径的权重和取整方式相同。只有确认不带透明度的 WIC 格式才跳过棋盘背景合成。

## Preview and navigation · 预览与翻图

When a progressive JPEG starts with an interleaved DC-only scan, the [virtual block callbacks](../codec/progressive.h) keep one coefficient per block and a small row window for the first component. Other components use zeroed pages from the start. libjpeg-turbo still decodes the image. Later scans expand rows of the first component as needed. Only the last forward, non-smoothed output pass can return an already consumed prefix of each plane. The first component releases 2 MiB. Each dimension subsampled by at least two halves that threshold for the other components, down to 512 KiB for 4:2:0. Other scan layouts use the default memory manager.

渐进式 JPEG 首次扫描覆盖全部分量且只含直流系数时，第一分量的每个块先保存一个系数，另留少量工作行。其余分量直接使用系统零页。后续扫描按需逐行展开第一分量。只有最后一次按顺序输出且关闭块平滑时，才归还已经读过的前缀。第一分量的阈值是 2 MiB，其他分量每有一个方向的采样数减半，阈值也减半。4:2:0 的色度分量读完 512 KiB 即可释放该段内存。其他扫描布局沿用 libjpeg-turbo 默认内存管理。

A folder scan stores one parent path and sorted names. A shared prefix is compared once, keeping numeric runs intact. For 256 or more names, the album keeps a single UTF-8 buffer with byte offsets when all names allow lossless conversion. Otherwise it retains the original Windows strings. An explicit selection keeps full paths from every folder. Both caches use positions in the current album. Opening another album invalidates pending work and clears the caches. Prefetch waits until sorting finishes.

单目录只存一份父路径和排好序的文件名。排序时跳过相同的前缀，保留完整的连续数字。文件名达到 256 个时，用一段 UTF-8 文本和偏移量保存。只要有一个文件名无法无损转换，就保留所有原始系统字符串。跨目录多选保留完整路径。两类缓存以当前列表的序号为键。切换列表时取消旧任务并清空缓存，排序完成后才允许预取。

### Windows ARM64 experiment · ARM64 实验分支

On large opens, [row packing](../src/jpeg/strips/pipeline.rs) can overlap the JPEG reader. Two reusable slots each hold at most 64 KiB. Only initialized bytes enter the queue. The helper exits before the decode returns, including on cancellation. The synchronous path remains available if a slot or a thread cannot be allocated.

直接打开大图时，[行编码](../src/jpeg/strips/pipeline.rs) 可与 JPEG 读取并行进行。两个可复用的缓冲区各不超过 64 KiB，只接收已经写好的像素。无论成功还是取消，解码返回前都会等辅助线程退出。无法分配缓冲区或创建线程时沿用同步路径。

For progressive JPEGs starting with a shared DC scan, the [ARM64 scan reader](../codec/scans_arm64.h) can keep up to twelve subsequent libjpeg cursors over a single compressed input of at most 8 MiB. Input pages are committed in 128 KiB chunks until the preview is sent. Only then does the decoder read and index the remaining scans. It replays the frame and table headers, then advances each scan in order over a shared band before the inverse DCT. Each cursor checks the previous scan’s coefficient precision. The original decoder owns preview and output. The input snapshot, cursors and coefficient storage are freed on success, error or cancellation.

对于以全分量直流扫描开始的渐进式 JPEG，[ARM64 扫描读取器](../codec/scans_arm64.h) 在最多 8 MiB 的压缩输入上为后续至多 12 轮扫描分别保留 libjpeg 读取位置。交付预览前，解码器每次只为最多 128 KiB 输入提交内存，之后再读取剩余数据并建立扫描索引。各轮按文件顺序更新同一带的系数，经过精度检查后再做反变换。预览和最终输出由原解码器负责。成功、取消或失败都会释放临时内存。

For other scan layouts or larger inputs, the [ARM64 decoder](../codec/progressive_arm64.h) keeps one working band per JPEG component. It stores DC values separately. Between AC scans it packs each group of 16 coefficients at its smallest supported width, with a raw fallback for dense bands. The original per-image limit still applies to the uncompressed dimensions. Only the pages needed for each band are committed. Temporary storage belongs to the current decode.

其他布局或更大的输入沿用原路径。[ARM64 解码器](../codec/progressive_arm64.h) 为每个 JPEG 分量保留一个工作区，单独保存直流系数。相邻扫描之间，每 16 个交流系数按实际范围无损压缩。压缩后更大的数据带直接保存原值。解码前仍按未压缩尺寸检查内存上限，解码时按需提交内存页。解码结束或取消时释放临时存储。

The [ARM64 row codec](../src/pixels/rows/arm64.rs) stores signed differences in groups of eight pixels. If both B−G and R−G stay constant, one byte describes the entire block header. Drawing restores just the green values and adds the saved differences. This lossless format lives only in memory.

[ARM64 行编码](../src/pixels/rows/arm64.rs) 每八个像素保存一组有符号差值。若 B−G 和 R−G 都保持不变，块头只需一个字节。绘制时只需还原绿色通道，再加上这两个差值就能得到原来的像素。这种无损格式只在内存中使用。

For the first wheel step, the [row index](../src/pixels/rows.rs) may refer to an earlier row only after a full byte comparison. The decoder tries up to twice the fitted width and height within the fitted image budget. If the grid does not fit, it replays the retained rows into the original allocation and requests detail on demand.

为保留第一格放大所需的像素，ARM64 在原有适窗内存预算内尝试保存宽高最多为适窗图两倍的解码结果。[行索引](../src/pixels/rows.rs) 只复用逐字节相同的行。超出预算时，解码器在原缓冲区里还原已经收到的行并生成适窗图，放大时再按需读取细节。

## Memory · 内存

[Cache](../src/cache.rs) counts pixel bytes. On a miss, make space for the outgoing unrotated frame before decoding its replacement. If the request is cancelled, a distant neighbor may need another decode. Up to 16 neighboring frames and the previous reading region share 16 MiB. Visible thumbnails have a separate 4 MiB allowance. Of that, [GDI filmstrip cells](../src/paint/film.rs) can use up to 256 KiB or 24 entries, whichever limit comes first. Match both the source bitmap ID and destination size. Closing the strip, changing albums or DPI, and idle trimming discard the cells. The current frame, active tile, temporary decoder storage and graphics resources are outside these budgets. A large progressive JPEG can require a substantial coefficient buffer. See [measurements](performance.md).

未命中缓存时，先为即将移入缓存的未旋转图片腾出空间，再解码目标图。中途取消时，较远的旧图可能需要重新解码。最多 16 张相邻图片和上一次阅读区域共用 16 MiB，缩略图另有 4 MiB，其中为 GDI 胶片格预留 256 KiB，最多 24 格。位图编号和目标尺寸同时匹配才复用。关闭胶片条、切换相册、改变 DPI 或空闲回收都会清空胶片格。这个预算只覆盖可淘汰的像素缓存。当前帧、正在显示的局部区域、解码缓冲和图形资源另算。渐进式 JPEG 的系数缓冲会抬高峰值。

[Fitted frames](../src/pixels.rs) can store three bytes per pixel with each row aligned to four bytes. The JPEG strip reducer writes BGR after interpolation. Opaque scaled WebP and WIC photos that already return 24-bit BGR can use the same storage. GDI draws it directly at native size. Zooming expands at most one extra source row at a time. Direct2D uploads up to 32 converted rows at a time. Scaled opaque WIC tiles and JPEG crops can use BGR as well. Transparent images and clipboard decodes keep BGRA.

部分适窗画面每个像素只存三个颜色字节，每行补齐到四字节的倍数。分段缩放的 JPEG 在插值后保存 BGR，不透明的缩小版 WebP 和已经输出 24 位 BGR 的部分系统解码结果也可复用这种布局。等尺寸时 GDI 直接绘制，局部放大最多额外展开一行，Direct2D 每次最多转换并上传 32 行。缩放后的不透明 WIC 图块和 JPEG 局部区域也可以用 BGR。透明图和复制原图仍用 BGRA。

[Direct JPEG opens](../src/pixels/rows.rs) may retain the scaled decoder grid for one 1.2× zoom step. This requires an upright image, a grid of at most 4096 pixels on each side, SSSE3 and BMI2. [Lossless row encoding](../src/pixels/rows/delta.rs) works on the opaque scaled pixels. It does not modify the source file. The fitted buffer pays for the encoded rows and index. If a row would exceed the budget, the decoder replays previous rows into that same allocation and continues fitting the rest of the image. Navigation, prefetch and thumbnails skip this encoding. With a progressive image, it applies only to the final pass.

直接打开方向正常的 JPEG 时，程序会尝试保留足够放大一格的解码结果。缩小后的网格每边最多 4096 像素，处理器需支持 SSSE3 和 BMI2。逐行无损编码只处理已解码的不透明像素，原文件保持不变。编码结果和索引共用适窗图预算。某一行超出预算时，程序在原缓冲区内还原已读的行，接着完成适窗缩放。翻图、预取和缩略图跳过这一步。渐进式 JPEG 只在最后一遍解码时尝试保留网格。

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
