# Build on Windows · 在 Windows 上构建

Use a clean checkout on Windows 11 x64. The viewer uses the Rust GNU target. Node.js, Chromium and Python run at build time only.

请在 Windows 11 x64 的全新检出目录里操作。项目使用 GNU 工具链。Node.js、Chromium 和 Python 只用于构建，不随查看器运行。

## Prerequisites · 准备

- [rustup](https://rustup.rs/) with the x86-64 GNU host, rustfmt and Clippy
- [PowerShell 7](https://github.com/PowerShell/PowerShell), [Python 3.12](https://www.python.org/), [Node.js 22](https://nodejs.org/) with npm, curl and [7-Zip](https://www.7-zip.org/)
- A working internet connection for the first build. 首次构建需要联网。

From the repository root in PowerShell 7, run the same checks as CI. 在仓库根目录用 PowerShell 7 执行以下命令。

~~~powershell
$env:RUSTUP_TOOLCHAIN = '1.101.0-x86_64-pc-windows-gnu'
rustup toolchain install $env:RUSTUP_TOOLCHAIN --profile minimal --component rustfmt --component clippy
.\scripts\windows.ps1 -Check
~~~

| Output · 输出 | Contents · 用途 |
| --- | --- |
| `target/release/BlinkView.exe` | Viewer · 单文件程序 |
| `dist/BlinkView-v*-win-x64-Setup.exe` | Interactive installer · 安装向导 |
| `dist/BlinkView-v*-win-x64.zip` | Portable app, guides and notices · 便携版、使用说明和许可文件 |
| `dist/SHA256SUMS.txt` | Checksums for both packages · 两个包的校验值 |

`-Check` adds rustfmt, Clippy and four setup lifecycle tests. The tests compile a separate installer that redirects both scopes into temporary directories and disposable HKCU keys. They do not exercise a real administrator consent prompt or write system-wide associations. For interactive verification see [bench](bench/README.md).

`-Check` 额外运行格式检查、Clippy 和四组安装测试。测试版把两种安装范围都映射到临时目录和临时 HKCU 子键。真实 UAC 确认与系统级关联需要在可还原的 Windows 测试环境中另行验证。窗口操作测试见 [bench](bench/README.md)。

## Rebuilds · 重复构建

The build downloads Zig 0.14.1, libjpeg-turbo 3.2.2, the Rust 1.101.0 target archive for its notices and NSIS 3.13. [windows.ps1](scripts/windows.ps1) verifies SHA-256 before extracting them into ignored directories. It also installs the locked playwright-core under `scripts` and a local Chromium for rasterizing the SVG icon and creating test images. The Rust dependencies are pinned by `Cargo.lock`.

构建脚本下载并校验工具和依赖，只解包到本地目录。已有 Playwright 和 Chromium 时可将 `$env:PWCORE` 指向 `playwright-core` 模块目录。7-Zip 不在默认位置时传入 `-SevenZip`。

- Pass `-ToolCache` to share the four verified downloads across builds. With these files, Cargo packages, Playwright and Chromium available locally, pass `-Offline`.
- `scripts/reproduce.ps1` fixes the release timestamp and remaps build paths. It stages three Windows import libraries under `target/runtime-imports` to keep the link order independent of the Rust installation path. Pass `-ExpectedSha256` to compare the executable with a known build.
- The JPEG bridge, Windows resources and test fixtures are regenerated. Keep private files out of `tests/samples/`.
- The packagers protect existing outputs with different hashes. Before a new build of the same version, move old packages to another folder or use a fresh checkout.
- Do not distribute the generated installer as a signed binary unless a maintainer has signed it.

使用 `-ToolCache` 可以复用四个已校验的下载文件。Cargo、Playwright 和浏览器缓存齐全后可传入 `-Offline`。构建会重新生成 `tests/samples/` 里的样片，请将自己的图片另存。打包脚本不会覆盖已有的同名异值文件。同一版本重新打包时，请先移走旧产物或使用新的构建目录。

构建脚本固定时间戳，映射本机路径，并将三个 Windows 导入库放在构建目录下，以免 Rust 安装路径改变链接顺序。可用 `-ExpectedSha256` 对照已知版本核验程序。

For the bilingual site and deployment workflow see [Website](docs/website.md). 官网构建与部署见[网站说明](docs/website.md)。

## Windows ARM64 experiment · ARM64 实验分支

Use a clean Windows 11 ARM64 checkout with Visual Studio C++ tools for ARM64, the Windows SDK, Edge, 7-Zip on PATH, PowerShell 7, Python 3.12+, Node.js and rustup. Run the build in its own PowerShell process to keep the MSVC environment separate from x64 builds.

请在 Windows 11 ARM64 上用干净的源码目录构建。需要 Visual Studio ARM64 C++ 工具、Windows SDK、Edge、可从命令行调用的 7-Zip、PowerShell 7、Python 3.12 及以上版本、Node.js 和 rustup。用独立的 PowerShell 进程运行脚本，避免影响 x64 工具链。

~~~powershell
rustup toolchain install 1.101.0-aarch64-pc-windows-msvc --profile minimal --component rustfmt --component clippy
rustup run 1.101.0-aarch64-pc-windows-msvc pwsh -NoProfile -File scripts/arm64.ps1
$viewer = 'target/aarch64-pc-windows-msvc/release/BlinkView.exe'
python bench/arm64.py $viewer
python bench/smoke.py $viewer --renderer auto,gdi
~~~

[Experimental CI](.github/workflows/arm64.yml) runs only on pushes to `experiment/windows-arm64`. It checks the native process, exercises the viewer with generated images and compares the x64 executable against v1.1.0. The job rebuilds the first ARM64 commit on the same runner. It alternates both viewers on a repeating test pattern and a 24 MP crop resampled from the site’s coastal image. Hosted timings are diagnostic. The workflow publishes no packages.

[实验 CI](.github/workflows/arm64.yml) 仅在推送到 `experiment/windows-arm64` 时运行。它检查 ARM64 原生进程，用合成图片测试看图操作，并核对 x64 程序与 v1.1.0 的 SHA-256。它在同一台运行器上重新构建初版 ARM64，交替测试重复图案和从官网海岸图片裁切、放大得到的 2400 万像素样本。共享运行器上的耗时仅供排查问题。实验流程不发布任何安装包或程序。
