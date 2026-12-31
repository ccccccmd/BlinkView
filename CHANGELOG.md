# Changelog · 更新记录

## 1.2.1

### Faster JPEG zoom on x64

- On Intel and AMD PCs, BlinkView can reuse detail from the first decode when you zoom in one wheel step. This avoids a second pass over the photo when the extra detail fits in memory.
- Large progressive JPEGs can now decode in small bands on x64. This reduces peak memory when opening a photo or zooming into part of it.
- BlinkView selects faster decoding and scaling paths when the processor supports them. Older x64 CPUs still work without BMI2 or AVX2.

Choose `win-x64` for Intel or AMD and `win-arm64` for Windows 11 on Arm. Close BlinkView before upgrading. Keep the same installation scope and folder, or extract the portable ZIP to a new folder. Windows 10 x64 requires version 1607 or later and remains untested. The app and installers are unsigned. Verify your download with `SHA256SUMS.txt`.

### x64 放大 JPEG 更快

- 在英特尔和 AMD 电脑上，滚轮放大一格时，BlinkView 可以复用打开照片时解码出的细节。只要内存预算允许，就能省去一次重复解码。
- x64 版支持分块解码大型渐进式 JPEG，降低打开照片和局部放大时的峰值内存占用。
- 程序会根据处理器能力选择解码和缩放方式。没有 BMI2 或 AVX2 指令集的 x64 电脑仍可使用。

英特尔和 AMD 电脑选 `win-x64`，搭载 ARM 处理器的 Windows 11 电脑选 `win-arm64`。升级前请关闭 BlinkView，沿用原安装范围和目录。便携版请解压到新文件夹。Windows 10 仅限 x64，需 1607 或更高版本，尚未实测。程序和安装包尚未签名，请用 `SHA256SUMS.txt` 核对下载文件。

## 1.2.0

### Native Windows on Arm support

BlinkView now runs natively on Windows 11 ARM64. The ARM64 decoder shows a preview of large progressive JPEGs, then processes the remaining scans in small bands to limit peak memory. Where the image fits the memory budget, one wheel step can show detail without decoding the file again.

- **Intel or AMD PCs** · Choose `win-x64`. The x64 viewing and decoding paths are unchanged.
- **Windows 11 on Arm** · Choose `win-arm64`. Both architectures have an installer and a portable ZIP.

Close BlinkView before upgrading. Keep the same installation scope and folder, or extract the portable ZIP to a new folder. Tested on Windows 11. Windows 10 x64 version 1607 or later remains untested. The app and installers are unsigned. Check the download against `SHA256SUMS.txt`.

### 原生支持 Windows 11 ARM64

ARM64 版打开大幅渐进式 JPEG 时，先显示预览，再分块处理后续扫描，降低峰值内存。内存允许时，滚轮放大一格就能看到清晰细节，无需重新解码。

- **英特尔或 AMD 电脑** · 选 `win-x64`。x64 版沿用原来的看图和解码逻辑。
- **搭载 ARM 处理器的 Windows 11 电脑** · 选 `win-arm64`。两种架构都提供安装版和便携版。

升级前请关闭 BlinkView，沿用原来的安装范围和目录。便携版请解压到新文件夹。两个版本均已在 Windows 11 上实测。Windows 10 仅限 x64，需 1607 或更高版本，尚未实测。程序和安装包尚未签名，请用 `SHA256SUMS.txt` 核对下载文件。

## 1.1.0

### What’s new

- Press **S** to save your language, mouse wheel, toolbar and zoom preferences. BlinkView stores those four settings locally and keeps no image history.
- Set the wheel to browse photos. **Ctrl + wheel** still zooms around the pointer. Press **W** to read a tall screenshot and scroll through it.
- Large progressive JPEGs can show a preview while the rest decodes. When there’s room in the existing memory budget, BlinkView keeps enough detail for the first zoom step.
- The viewer reuses thumbnails and trims the photo and filmstrip caches after six idle seconds. Their combined limit drops from 32 to 20 MiB.

**Windows 11 x64** · To upgrade, close BlinkView and run the installer with the same scope and folder. For the portable edition, extract the ZIP to a new folder. The app and installer are unsigned. Check your download against `SHA256SUMS.txt`.

### 本次更新

- 按 **S** 打开设置，保存界面语言、滚轮操作、工具栏显示方式和放大效果。程序只在本机保存这四项偏好，不记录看过的图片。
- 滚轮可以改成翻图。按住 **Ctrl** 滚动仍能围绕鼠标指针缩放。按 **W** 适宽阅读长截图时，滚轮会在图内上下滚动。
- 打开大幅渐进式 JPEG 时，先显示预览，再补全细节。内存预算允许时，程序会保留放大一格所需的细节，减少重复解码。
- 翻图时复用缩略图，相邻照片和胶片条的缓存上限合计从 32 MiB 降至 20 MiB，空闲六秒后回收。

**Windows 11 x64** · 升级前请关闭 BlinkView，选择原来的安装范围和目录。便携版请解压到新文件夹。程序和安装包尚未签名，请用 `SHA256SUMS.txt` 核对下载文件。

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
