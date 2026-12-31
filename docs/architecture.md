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

For sequential JPEGs, the x64 [build](../rebuild-codec.ps1) compiles the Huffman decoder from the same verified libjpeg-turbo release with BMI2 enabled. The [C bridge](../codec/jpeg.c) checks CPUID once per decoder initialization. Only the extra object requires BMI2. Processors without it keep the original library path. Between rows, x64 can refill the existing [64 KiB input buffer](../codec/source.h) before the entropy decoder runs out of lookahead. ARM64 uses its own archive.

x64 [构建脚本](../rebuild-codec.ps1) 先校验同一版本的 libjpeg-turbo 源码包，再为顺序式 JPEG 的霍夫曼解码模块额外编译一份 BMI2 版本。[C 接口](../codec/jpeg.c) 在解码器初始化时检查 CPU 能力，无 BMI2 时调用原有版本。x64 在两行之间提前补充[输入缓冲区](../codec/source.h)的剩余空间，维持霍夫曼解码所需的预读量，缓冲区仍为 64 KiB。ARM64 继续使用独立的库。

## Preview and navigation · 预览与翻图

For a large progressive JPEG with an interleaved DC-only first scan, the [decoder](../codec/progressive.h) keeps one DC value per block for the preview. For compatible inputs, [libjpeg cursors](../codec/scans.h) refine one band at a time, preserving file order for each component. The decoder reads the input in chunks of at most 128 KiB until the preview is ready. It reads and indexes the remaining bytes after delivering the preview. On x64 the decoder then releases whole pages that contain only the consumed prefix.

大型渐进式 JPEG 的首轮扫描如果只含全部分量的直流系数，[解码器](../codec/progressive.h) 为每个块保留一个直流值来生成预览。扫描布局兼容时，[各轮扫描](../codec/scans.h) 逐个行带处理，每个分量都按文件中的顺序细化。生成预览前每次最多读取 128 KiB，交付预览后再读取剩余内容并建立索引。x64 在各扫描轮次准备好后，释放完全位于已读文件前缀内的内存页。

ARM64 accepts up to 8 MiB and 12 more scans. On x64 the input snapshot is capped at both 32 MiB and half the estimated size of the uncompressed coefficients. It can hold up to 32 scans after DC. Large [cropped zooms](../codec/tiles_x64.h) on x64 reuse these cursors without drawing a preview. They still consume skipped bands and validate the tail. A partial progression or unsupported layout falls back before returning pixels.

ARM64 的输入上限为 8 MiB，直流扫描后最多再读 12 轮。x64 输入上限取 32 MiB 与未压缩系数估算大小一半中的较小值，直流扫描后最多再读 32 轮。x64 [局部放大](../codec/tiles_x64.h)大图时复用同一套扫描游标，省去预览绘制，仍会处理跳过的行带并校验尾部。扫描精度不足或布局不兼容时，在交付像素前退回常规解码。

On x64 the cursors share a temporary table allocation of 8 KiB per scan. Extra requests go to libjpeg. For three-component images with at least 3 MiB of single-component entropy data, [one temporary worker](../codec/parallel_x64.h) can process the second and third planes on a separate core. Both groups finish before an interleaved scan or a band change. Errors return to the calling thread after the join. The serial path remains available on a single CPU or if the worker cannot be created.

x64 每轮扫描预留 8 KiB，共用一块临时内存存放解码表。不够时由 libjpeg 继续分配。三分量图片的单分量扫描数据合计达到 3 MiB 时，可用[一个临时线程](../codec/parallel_x64.h)处理第二和第三分量。进入交错扫描或切换行带前，两组任务必须都已完成。出错时也先等两组结束，再交回调用线程。单核环境或无法创建线程池时仍可串行解码。

When the input is too large or its scans need a single reader, the decoder saves the bands between scans. It packs groups of 16 coefficients with [SSE2](../codec/bands_x64.h) or [NEON](../codec/bands_arm64.h), keeping dense bands verbatim. The limit still applies to the uncompressed coefficient size. On x64 the DC plane and working rows share a reservation with the bands. Packing scratch is allocated on first use. Completion, cancellation and errors release the workspace. Other first-scan layouts keep libjpeg’s default memory manager.

如果文件更大或只能顺序读取，解码器会在两轮扫描之间暂存系数。每 16 个系数一组，用 [SSE2](../codec/bands_x64.h) 或 [NEON](../codec/bands_arm64.h) 无损压缩。压缩无收益的行带保留原值，容量上限仍按未压缩的系数计算。x64 把直流系数和工作行放在同一段预留地址空间里，首次需要压缩时才申请临时缓冲区。完成、取消和出错时都会释放这些内存。首轮扫描布局不符合条件时，沿用 libjpeg 默认的内存管理。

A folder scan stores one parent path and sorted names. A shared prefix is compared once, keeping numeric runs intact. For 256 or more names, the album keeps a single UTF-8 buffer with byte offsets when all names allow lossless conversion. Otherwise it retains the original Windows strings. An explicit selection keeps full paths from every folder. Both caches use positions in the current album. Opening another album invalidates pending work and clears the caches. Prefetch waits until sorting finishes.

单目录只存一份父路径和排好序的文件名。排序时跳过相同的前缀，保留完整的连续数字。文件名达到 256 个时，用一段 UTF-8 文本和偏移量保存。只要有一个文件名无法无损转换，就保留所有原始系统字符串。跨目录多选保留完整路径。两类缓存以当前列表的序号为键。切换列表时取消旧任务并清空缓存，排序完成后才允许预取。

### One wheel step · 单格放大

When opening an upright JPEG, BlinkView can keep the scaled decoder output for a 1.2× zoom. The grid must cover the requested scale, fit within 4096 pixels per side and contain at most four times as many pixels as the fitted image. The [row index](../src/pixels/rows.rs) and lossless rows share the fitted BGR budget. A row can reference one of the previous 64 rows only after a byte-for-byte match. If packing fails, the decoder replays the accepted rows in place and continues the ordinary fit. Later zooms request missing detail on demand. Navigation, prefetch, thumbnails and progressive previews skip this step.

直接打开方向正常的 JPEG 时，BlinkView 会尝试保留足够放大一格（1.2 倍）的像素。解码结果每边不超过 4096 像素，总像素数最多为适窗图的四倍。无损编码后的像素和[行索引](../src/pixels/rows.rs) 共用适窗 BGR 图的内存预算。每行最多回查前 64 行，逐字节相同时才复用。空间不足时，在原缓冲区内还原已接收的行并完成适窗缩放，放大时再按需解码。翻图、预取、缩略图和渐进式预览都跳过这一步。

On x64, the [row codec](../src/pixels/rows/delta.rs) requires SSSE3 and BMI2. Each eight-pixel block has one byte describing three widths for changes in G, B−G and R−G. The encoder stores signed differences in the low bits. The decoder sign-extends each field before reconstructing the row. AVX2 can restore eight pixels at once and [blend rows](../src/raster/vertical.rs) with the same rounding as the portable path. CPUs without the required packing instructions use the fitted image.

x64 的[行编码](../src/pixels/rows/delta.rs) 需要 SSSE3 和 BMI2。每八个像素用一个字节记录 G、B−G 和 R−G 三组差值的位宽。写入时保留有符号差值的低位，读取时先扩展符号位，再逐像素还原。支持 AVX2 时，一次还原八个像素，[行间插值](../src/raster/vertical.rs) 的取整结果与通用算法一致。缺少行编码所需指令的机器直接使用适窗图。

On x64, a retained JPEG grid with more than twice the fitted pixel count can use the bytes saved over a fitted BGR image for larger [GDI batches](../src/raster.rs). After allowing for the row index, an expanded row, the filter and two sampled rows, the output band can grow from 16 to 64 lines. For disjoint control repaints, GDI checks visibility in 16-line strips before expanding rows.

x64 保留的 JPEG 网格超过适窗图像素数的两倍时，[GDI 绘制](../src/raster.rs)可使用相对适窗 BGR 图节省的空间。在扣除行索引、展开行、插值参数和两行采样结果后，每批输出可从 16 行增加到最多 64 行。局部刷新多个控件时，先按 16 行检查可见区域，跳过中间无须重绘的部分。

On ARM64 the [NEON codec](../src/pixels/rows/arm64.rs) uses a single header byte when both color differences stay constant. On large opens [row packing](../src/jpeg/strips/pipeline.rs) can run alongside the decoder. Two reusable buffers each hold at most 64 KiB. The worker exits before the decoder returns, including on cancellation. Allocation or thread creation failure falls back to synchronous processing.

ARM64 使用 [NEON 行编码](../src/pixels/rows/arm64.rs)。两组色差都不变化时，块头只占一个字节。打开大图时，[逐行编码](../src/jpeg/strips/pipeline.rs) 可与解码并行，轮流使用两个各不超过 64 KiB 的缓冲区。即使取消解码，也会等辅助线程退出。内存分配或线程创建失败时改用同步处理。

## Memory · 内存

[Cache](../src/cache.rs) counts pixel bytes. On a miss, make space for the outgoing unrotated frame before decoding its replacement. If the request is cancelled, a distant neighbor may need another decode. Up to 16 neighboring frames and the previous reading region share 16 MiB. Visible thumbnails have a separate 4 MiB allowance. Of that, [GDI filmstrip cells](../src/paint/film.rs) can use up to 256 KiB or 24 entries, whichever limit comes first. Match both the source bitmap ID and destination size. Closing the strip, changing albums or DPI, and idle trimming discard the cells. The current frame, active tile, temporary decoder storage and graphics resources are outside these budgets. A large progressive JPEG can require a substantial coefficient buffer. See [measurements](performance.md).

未命中缓存时，先为即将移入缓存的未旋转图片腾出空间，再解码目标图。中途取消时，较远的旧图可能需要重新解码。最多 16 张相邻图片和上一次阅读区域共用 16 MiB，缩略图另有 4 MiB，其中为 GDI 胶片格预留 256 KiB，最多 24 格。位图编号和目标尺寸同时匹配才复用。关闭胶片条、切换相册、改变 DPI 或空闲回收都会清空胶片格。这个预算只覆盖可淘汰的像素缓存。当前帧、正在显示的局部区域、解码缓冲和图形资源另算。渐进式 JPEG 的系数缓冲会抬高峰值。

[Fitted frames](../src/pixels.rs) can store three bytes per pixel with each row aligned to four bytes. The JPEG strip reducer writes BGR after interpolation. Opaque scaled WebP and WIC photos that already return 24-bit BGR can use the same storage. GDI draws it directly at native size. Zooming expands at most one extra source row at a time. Direct2D uploads up to 32 converted rows at a time. Scaled opaque WIC tiles and JPEG crops can use BGR as well. Transparent images and clipboard decodes keep BGRA.

部分适窗画面每个像素只存三个颜色字节，每行补齐到四字节的倍数。分段缩放的 JPEG 在插值后保存 BGR，不透明的缩小版 WebP 和已经输出 24 位 BGR 的部分系统解码结果也可复用这种布局。等尺寸时 GDI 直接绘制，局部放大最多额外展开一行，Direct2D 每次最多转换并上传 32 行。缩放后的不透明 WIC 图块和 JPEG 局部区域也可以用 BGR。透明图和复制原图仍用 BGRA。

The x64 [toolbar atlas](../src/paint/symbols/atlas.rs) stores one bit per mask pixel and one byte per nonzero alpha value. A cache miss expands one 48 × 48 mask on the stack. The source images, tinting and DPI sampling are unchanged.

x64 的[工具栏图标](../src/paint/symbols/atlas.rs)用位图标记非透明像素，只为这些位置保留原始透明度值。缓存未命中时，在栈上还原一张 48 × 48 的蒙版。原图、着色和 DPI 采样方式保持不变。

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
