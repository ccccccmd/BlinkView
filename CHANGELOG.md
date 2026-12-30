# Changelog · 更新记录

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
