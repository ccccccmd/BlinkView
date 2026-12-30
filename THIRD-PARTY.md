# Third-party notices · 第三方组件

BlinkView is licensed under Apache 2.0. The components below retain their own licenses. Both Windows packages include the applicable notices under `licenses/`.

BlinkView 自有代码使用 Apache 2.0 许可证。以下组件各自保留原许可。安装版和便携版的 `licenses` 目录包含相应的声明。

This software is based in part on the work of the Independent JPEG Group.

| Component · 组件 | Use · 用途 | Notices · 许可文件 |
| --- | --- | --- |
| [libjpeg-turbo 3.2.2](https://github.com/libjpeg-turbo/libjpeg-turbo/tree/3.2.2) | JPEG decoding · JPEG 解码 | `licenses/libjpeg-turbo/LICENSE.md`, `README.ijg` |
| [libwebp 1.6.0](https://chromium.googlesource.com/webm/libwebp/) | WebP decoding · WebP 解码 | `licenses/libwebp/COPYING`, `PATENTS` |
| [libwebp-sys 0.14.5](https://crates.io/crates/libwebp-sys/0.14.5) | Rust bindings · Rust 接口 | `licenses/crates/libwebp-sys-0.14.5/MIT.txt` |
| [windows-rs](https://github.com/microsoft/windows-rs) and Cargo dependencies | Windows APIs and build tools · 系统接口与构建工具 | `licenses/crates/`, `licenses/dependencies.txt` |
| [Rust](https://www.rust-lang.org/policies/licenses) | Standard library · 标准库 | `licenses/rust/` |
| [NSIS 3.13](https://nsis.sourceforge.io/License) | Windows setup with zlib compression · 安装程序 | zlib/libpng, Copyright (C) 1999–2026 Contributors |

The packages include the MIT terms for the locked crates, plus the Unicode license for unicode-ident. The libwebp-sys archive declares MIT without a separate license text. Its entry includes the authors in its Cargo metadata and the standard MIT grant. The bundled WebP library has its own notices.

安装包保留各个 crate 的 MIT 条款及 unicode-ident 的 Unicode 许可。libwebp-sys 的发行归档声明 MIT，未附单独许可文本，随包按 Cargo 元数据列出作者并附上标准条款。WebP 库另附许可和专利声明。

Windows provides WIC, GDI, Direct2D and DirectWrite. Zig, 7-Zip, Python, Node.js, Playwright and Chromium are development tools and are not shipped in the viewer.

WIC、GDI、Direct2D 和 DirectWrite 由 Windows 提供。Zig、7-Zip、Python、Node.js、Playwright 和 Chromium 只在开发和构建时使用。
