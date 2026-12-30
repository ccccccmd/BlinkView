# Contributing · 参与开发

Small, focused changes are easiest to review. Open an issue before changing a default shortcut, adding an image decoder or introducing a background task. Include the user action and expected behavior.

建议一次提交解决一个问题。更换默认快捷键、增加解码器或后台任务前，请先在 Issue 中说明使用场景和预期行为。

## Code · 代码

- Start with [the build instructions](BUILD.md) and [interaction contract](docs/architecture.md). Keep file I/O and decoding off the window thread. Check image dimensions and arithmetic before allocation.
- Run `.\scripts\windows.ps1 -Check` in PowerShell 7 on Windows x64. Use the [window tests](bench/README.md) for interaction changes. For performance work include comparable measurements, sample dimensions and the renderer.
- Keep user-facing text in English and Simplified Chinese. Test both locales. Follow [the site checks](docs/website.md) for website changes.
- Review `git diff --cached` before committing. Leave private photos, dumps, generated resources, build outputs and credentials out of Git.

修改前先看[构建说明](BUILD.md)和[交互约束](docs/architecture.md)。文件读取和解码放在后台，分配内存前核对尺寸与乘法溢出。修改交互后运行[窗口测试](bench/README.md)，性能改动应附同条件的前后数据。界面、说明和官网文案需同时覆盖中英文。提交前检查暂存区，不要提交私人照片、转储、生成资源、安装包或凭据。

## Reports · 问题反馈

Include the BlinkView version, Windows build, file type and dimensions, steps, expected behavior and what happened. Prefer a minimal generated sample. See [Security](SECURITY.md) for sensitive reports and [Code of conduct](CODE_OF_CONDUCT.md) for community expectations.

请附程序版本、Windows 版本、图片格式和尺寸、复现步骤、预期行为和实际结果。优先使用可公开的合成样片。涉及安全问题请先看[安全反馈](SECURITY.md)。社区交流请遵循[行为准则](CODE_OF_CONDUCT.md)。
