# Changelog · 更新记录

## 1.1.4

- Opening a large JPEG can keep enough detail for one wheel step in the existing fit budget. If the scaled pixels don't fit, the decoder reuses that allocation for the fitted image. Browsing still favors ready-to-draw frames.
- File sorting skips the shared part of camera filenames without splitting numbers. Native-size opaque BGR photos can go straight into the browsing cache.
- Wheel events already in the queue share a decode request and retain their individual cursor positions. The software renderer plans adjacent samples once and uses AVX2 where supported.
- Zoomed JPEG regions can be reduced as they decode. Opaque Windows-decoded BGR regions and the first page of a tall PNG use three color bytes per pixel when scaled. Small PNGs can reuse the open file's bytes.

直接打开大幅 JPEG 时，程序会在原有适窗内存预算内，尽量留住滚轮放大一格需要的细节。空间不足时，解码器复用同一块内存生成适窗图。翻图缓存仍保留能直接绘制的画面。

同目录排序时跳过文件名的相同前缀，并保留完整的数字。原尺寸的不透明 BGR 照片可以直接存入翻图缓存。连续滚动时，程序按顺序处理每次滚动的鼠标位置，合并队列里重复的解码请求。支持 AVX2 的电脑会批量读取缩放所需的相邻像素。JPEG 局部放大可以边解码边缩放。不透明的 BGR 图片缩放区域和长 PNG 适宽首屏可以每像素只存三个颜色字节。小 PNG 可以直接复用第一次打开文件时读到的数据。

## 1.1.3

- BlinkView recognizes PNG files by their signature and opens them with the Windows PNG decoder. If that fails, Windows can still select another decoder.
- When you press W on a tall PNG, the viewer draws the navigation map while decoding the first page. It keeps fewer extra rows below that page.
- Sequential JPEG resizing uses four rows of temporary storage per strip. The progressive decoder can release subsampled color data sooner.
- Some scaled JPEG, WebP and Windows-decoded photos now keep only the three color bytes per pixel. Row padding is included in the cache budget. Transparent images and original-size copies keep their alpha channel.
- The filmstrip reuses scaled thumbnails within the existing 4 MiB budget. Large folders store file names together. After browsing stops, BlinkView releases the scaled cells and can retire its spare worker.

打开 PNG 时，程序根据文件头直接调用 Windows 的 PNG 解码器。如果初始化失败，仍由系统选择解码器。按 W 阅读长图时，导航栏和首屏解码可以同时进行，长 PNG 首屏下方也少存一部分像素。顺序 JPEG 分段缩放时一次只暂存四行，渐进 JPEG 能更早释放已读的部分色度数据。部分缩小后的不透明图片每像素只保存三个颜色字节，行尾补齐的字节也计入缓存。透明图和原图复制保留透明通道。胶片条复用已缩放的缩略图，仍计入原有的 4 MiB 上限。大目录集中存放文件名，空闲后释放胶片格缓存，备用线程没有任务时也会退出。

## 1.1.2

- Large progressive JPEGs can show the first scan before expanding the full coefficient buffers. The final pass can release the first 2 MiB of each component as it finishes reading that region.
- Folder views store the parent path once. The viewer keeps at most 16 neighboring frames within the existing 16 MiB limit. Going farther back may require decoding again.
- Opening a window does one layout pass. Reading a sharper area leaves the navigation map and filmstrip alone when their source stays the same.

部分大幅渐进式 JPEG 可以先显示预览，再展开完整解码缓冲，最终输出时可释放各分量开头已读完的 2 MiB。浏览同一目录时只存一份父路径。相邻图缓存仍限 16 MiB，最多保留 16 帧，回翻更远时可能重新解码。启动时合并重复布局，阅读长图时只更新需要补齐细节的区域。

## 1.1.1

- The window starts with the file name in place. GDI draws short captions directly and lets Windows lay out long or complex text.
- A single wheel step requests sharp detail immediately. Rapid steps share work, and releasing a drag requests the final view.
- On x64, horizontal scaling blends four pixels at a time with the same rounding as before. Large folders are sorted by file name before BlinkView builds the full paths.

窗口创建时就显示文件名。短标题直接绘制，长文件名和复杂文字仍由 Windows 排版。单次滚轮缩放或滚动长图时立即请求清晰细节，连续滚动时合并请求，松开拖动后立即补齐当前区域。x64 版横向缩放每次计算四个像素，保留原有取整规则。大目录先按文件名自然排序，再拼接完整路径。

## 1.1.0

- Press S or choose Settings from the right-click menu to save your language, mouse wheel, toolbar and pixel rendering defaults.
- The wheel can now switch photos. Ctrl + wheel still zooms. In fit-width mode the wheel scrolls through the current image.
- Saving preferences stores only these four options. BlinkView keeps no history of opened images.

按 S 或在右键菜单里选「设置」，可保存界面语言、滚轮操作、工具栏显示方式和放大效果。滚轮可改为翻图，Ctrl + 滚轮仍可缩放。适宽阅读时滚轮只在当前图片内滚动。配置文件只保存这四项，不记录看过的图片。

## 1.0.5

- When a scaled JPEG is still much larger than the window, BlinkView can now resize it in strips. Full-resolution copy and detail views keep their original pixels.
- Scrolling reuses pending image regions. Neighbor and thumbnail caches share a combined limit of 20 MiB, down from 32 MiB. Idle windows release them after six seconds.

较大的 JPEG 可分段缩放到窗口大小，原尺寸复制和局部放大保留原图细节。滚动长图时复用正在解码的区域。相邻图片和缩略图的缓存上限合计从 32 MiB 降到 20 MiB，闲置六秒后释放。

## 1.0.4

- GDI can display the first photo before drawing the toolbar. Starting on JPEG or WebP no longer loads COM for other formats.
- Progressive JPEGs below six megapixels go straight to the fitted image. Larger photos retain the early preview.

GDI 优先显示首图，随后绘制控件。打开 JPEG 和 WebP 时按需加载其他格式所用的系统组件。小于 600 万像素的渐进式 JPEG 直接显示适窗图，较大的照片保留预览。

## 1.0.3

- Added **Open with BlinkView** to the classic context menu for individual images. On Windows 11, choose **Show more options**. Setup leaves the default viewer unchanged.
- Interactive upgrades preselect the existing installation if BlinkView is installed only for all users.

为支持的 16 种图片扩展名增加「用 BlinkView 打开」右键菜单。Windows 11 上先点「显示更多选项」。默认看图器保持不变。电脑上只有所有用户版时，升级向导会自动选中原安装位置。

## 1.0.2

- Fixed first-time setup for both installation scopes. Setup now creates missing folders and distinguishes invalid paths, long names and inaccessible locations.
- Repair and uninstall now recognize the same folder under its Windows short name. The viewer and its icon are unchanged apart from the version number.

修复首次安装时把尚未创建的目录误判为无效路径的问题。当前用户和所有用户都可以使用默认目录或自选新目录。路径格式、长度和访问权限分别给出提示。修复和卸载时可识别同一目录的 Windows 短文件名。看图功能与图标保持不变。

## 1.0.1

- Added English and Simplified Chinese menus, help and setup. Press Ctrl + L to change language for the current session.
- Added a Windows installer with per-user and machine-wide scopes, a folder picker, optional desktop shortcut, Open with registration and an uninstaller. The portable ZIP remains available.
- Updated the window and installer icons from one SVG source. The image decoding and rendering paths carry over from 1.0.0.
- Added GitHub Actions builds, bilingual Pages and [1.0.1 measurements](docs/performance.md).

新增中英文菜单、帮助和安装向导。Ctrl + L 可切换当前会话的语言。默认只为当前用户安装，也可选所有用户和自定义目录。增加开始菜单入口、可选桌面快捷方式、「打开方式」注册及卸载，保留便携版。窗口与安装包共用雪峰图标。解码和绘制逻辑沿用 1.0.0。

## 1.0.0

- Shipped a native Windows x64 viewer with folder browsing, an optional filmstrip, zoom, rotation, full screen and a reading map for tall images.
- Reduced intermediate buffers in the JPEG and WebP paths. Fixed alpha compositing and the last visible row when resizing a tall image.
- Added real-window tests for rapid navigation, Unicode paths, damaged files and orientation.

首个 Windows x64 便携版支持按目录翻图、胶片条、缩放、旋转、全屏和长图导航。减少 JPEG 和 WebP 中间缓冲，修复透明像素合成和长图底部定位。增加真实窗口回归测试。
