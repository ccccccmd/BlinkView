<p align="center"><img src="assets/logo.svg" width="72" height="72" alt=""></p>
<h1 align="center">BlinkView</h1>
<p align="center">A lightweight Windows image viewer written in Rust. Native on x64 and ARM64.</p>
<p align="center">
  <a href="README.zh-CN.md" lang="zh-CN">简体中文</a> ·
  <a href="https://ccccccmd.github.io/BlinkView/">Website</a> ·
  <a href="https://github.com/ccccccmd/BlinkView/releases/latest">Download</a> ·
  <a href="https://github.com/ccccccmd/BlinkView/actions/workflows/ci.yml">CI</a> ·
  <a href="BUILD.md">Build</a> ·
  <a href="LICENSE">Apache 2.0</a>
</p>
<p align="center"><sub>Tested on Windows 11 x64 and ARM64. Windows 10 x64 requires version 1607 or later and remains untested.</sub></p>

![BlinkView displaying a mountain and its reflection at dusk](site/media/summit-en.webp)

<!-- guide -->
BlinkView opens the photo you picked before it reads the rest of the folder. You can move on while an image loads. If you change direction, the latest selection wins. BlinkView leaves your files untouched, works offline and exits when you close the window.

## Install or run directly

- To upgrade, close BlinkView and select the same install scope and folder. For the portable edition, extract the ZIP to a new folder.
- Check **System type** in Settings → System → About. Choose `win-x64` for Intel or AMD PCs and `win-arm64` for Windows 11 on Arm.
- Run the file ending in `-Setup.exe`. Install for the current user in `%LOCALAPPDATA%\Programs\BlinkView` or for all users in `%ProgramFiles%\BlinkView`. You can choose another folder. Installing for everyone requires an administrator.
- Right-click a single image. On Windows 10, choose **Open with BlinkView**. On Windows 11, choose **Show more options → Open with BlinkView**. Your default viewer stays the same.
- Setup also adds BlinkView to Start and Open with. The desktop shortcut is optional. To make BlinkView your default viewer, choose file types in Windows Settings → Apps → Default apps. To uninstall, select BlinkView under **Apps & features** on Windows 10 or **Installed apps** on Windows 11.
- For the portable edition, extract the ZIP and run `BlinkView.exe`. This edition does not register file associations.
- The binaries are unsigned. Check the SHA-256 values supplied with the release before running them.

## Disclaimer

BlinkView was developed primarily by AI. It is provided “as is” without warranties of any kind, express or implied. Keep backups of important photos.

Unless applicable law requires otherwise or the parties agree otherwise in writing, the authors and contributors are not liable for losses arising from the use of BlinkView or the inability to use it, including file corruption, data loss and work interruptions.

## View a folder or a selection

Drop a photo into the window or onto `BlinkView.exe`. Open a single file to browse its folder. Drop several files to browse just that selection. The viewer starts with the first file you picked, sorts numbers in filenames naturally and stops at either end. It skips subfolders.

| Action | Shortcut |
| --- | --- |
| Open, reload, show shortcuts | Ctrl + O, F5, F1 |
| Previous or next photo | ←, → or Space |
| Show or hide the filmstrip | G. Scroll over the strip or click a thumbnail |
| Fit the window, view at 100% | 0, 1 or double-click to switch |
| Zoom and pan | Use the wheel at the pointer. Drag to pan |
| Read a tall image | W fits the width. Scroll to read. Ctrl + wheel zooms |
| Page through a tall image | PgUp, PgDn, Home, End |
| Show details or the reading map | I. In a wide window drag the frame in the map |
| Rotate clockwise, toggle sharp pixels | R, P |
| Copy the full image at its current rotation | Ctrl + C |
| Switch English and Simplified Chinese | Ctrl + L, for the current session |
| Settings | S or Ctrl + comma |
| Toggle full screen | F or F11 |
| Leave help, leave full screen, close | Esc. Ctrl + W closes directly |

Right-click and choose Settings to change the language, keep the toolbar visible or show sharp pixels when zooming in. The wheel zooms by default. If you set it to change images, Ctrl + wheel still zooms and W still lets you scroll through a tall image. The right-click menu also switches between GDI (default) and hardware acceleration.

Use Tab and the arrow keys to change options. Save applies the changes. Esc cancels them. Both editions share `%LOCALAPPDATA%\BlinkView\settings-v1.ini`. BlinkView writes this file only when you save. It holds four options and no image paths.

## Formats and limits

JPEG, PNG, BMP and WebP work without additional codecs. HEIC, HEIF and AVIF support depends on Windows codecs. BlinkView shows the first frame of animated files. It does not edit, index or upload your pictures.

When you zoom in one wheel step, BlinkView can reuse JPEG detail it kept while opening the photo. Large progressive JPEGs can decode in small bands to reduce peak memory on both x64 and ARM64.

Nearby photos and thumbnails share a 20 MiB cache. The current image, visible detail, decoder buffers and graphics resources use additional memory. Some thumbnails stay blank when over budget. You can still select them.

BlinkView rejects oversized requests. The current limits are 28 million pixels for static WebP, 8 million for the first animated WebP frame and 33,554,432 for clipboard copies. Other decoders have their own limits.
<!-- /guide -->

## Development

[Build and package](BUILD.md) · [Architecture](docs/architecture.md) · [Benchmarks](bench/README.md) · [Measured results](docs/performance.md)

[Website development](docs/website.md) · [Release checklist](docs/releasing.md)

[Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md) · [Third-party notices](THIRD-PARTY.md)

Licensed under [Apache 2.0](LICENSE). This software is based in part on the work of the Independent JPEG Group.
