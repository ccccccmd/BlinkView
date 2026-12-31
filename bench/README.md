# Window tests and benchmarks · 验收与测量

Run the commands below in a Windows interactive session after the [build](../BUILD.md) has generated the sample images. Keep the desktop configuration fixed and avoid compiling during measurements. The harness opens only the specified viewer and closes its own test windows.

- **smoke** checks navigation, damaged images, the filmstrip, rotation, preview, detail and closing during a decode. The reported GPU flag shows whether Direct2D was available.
- **controls** checks alpha, transforms, Unicode paths, explicit selection and reload. **reading** checks the eight EXIF orientations, reading map, final row and toolbar visibility. Use a wide window for the map.
- **preferences** checks saving, cancellation, wheel behavior, the smallest window and failed writes with a disposable profile.
- **stress** uses 10,000 filenames backed by a few PNGs to exercise folder handling and rapid navigation.
- **startup** measures process launch to first and final fitted frame. **interaction** measures keyboard input. **motion** times immediate navigation, fit width and wheel input through the requested image or detail paint. Add `--settle` to the startup command for a separate memory pass. The harness uses `--desktop` to isolate the test desktop and `--trace-only` to avoid observer redraws. See [results and methodology](../docs/performance.md).

使用 Windows 交互会话，先按 [构建说明](../BUILD.md) 准备样片。脚本只启动指定的程序并关闭自己的测试窗口。测量时使用相同的桌面配置，避免并发编译。下面的命令从仓库根目录运行。

## 功能和压力

~~~powershell
$exe = 'target/release/BlinkView.exe'
python bench/smoke.py $exe --renderer auto,gdi,d2d
python bench/controls.py $exe
python bench/reading.py $exe --desktop
python bench/preferences.py $exe
python bench/stress.py $exe --desktop
~~~

- smoke 生成编号图片，核对连翻后窗口标题、颜色、损坏文件、胶片条、旋转、渐进解码、读取细节、加载时退出与原图散列。硬件不可用会回落到 GDI，实际路径以输出的 gpu 值为准。
- controls 覆盖中文和深层路径、透明背景、双击、旋转、窗口尺寸、多选、F5 和修复后的坏图。reading 检查八种方向、拖动导览、底部最后一行以及工具栏隐现，需要宽度足够显示导览的窗口。
- preferences 在独立临时目录中验证设置的保存、取消、损坏恢复、写入失败、最小窗口和滚轮操作。
- stress 用临时目录和少量不同内容的 PNG 创建 10,000 个文件名，其中大部分为硬链接。逐张确认 500 次切图，再交替发送 10 轮快速前进和后退，比较窗口资源数量，检查缓存和空闲回收。它测量目录与调度压力，不能代表一万张互不相同的大图。

To alternate two builds on one directory, use the same 20 MiB cache budget in both. 目录压力测试可以在同一个临时目录交替运行两个版本。两个版本均需符合 20 MiB 缓存上限。

~~~powershell
python bench/stress.py $exe --desktop --baseline path/to/BlinkView-v1.1.0.exe --runs 3
~~~

## GitHub Actions · 双架构压测

A push to `experiment/performance-ci` runs a quick comparison on x64 and native ARM64. In **CI → Run workflow**, select this branch and enable the full performance comparison. The CLI equivalent is below. A version tag on a revision containing this workflow requires a completed full run before the draft job can start.

推送到 `experiment/performance-ci` 会自动快测。完整压测可在 **CI → Run workflow** 选择该分支并勾选性能测试，也可使用下面的命令。含本工作流的版本标签在创建发布草稿前需要完成全量压测。

~~~sh
gh workflow run ci.yml --ref experiment/performance-ci -f performance=true
~~~

- Each runner downloads its own [v1.2.0 portable release](https://github.com/ccccccmd/BlinkView/releases/tag/v1.2.0). It checks the archive and executable SHA-256 hashes before launching the viewer. Compare within one job only. Identical binaries measure runner variation.
- **Quick** measures four 24 MP JPEGs in five rounds. **Full** adds PNG and WebP, uses 25 fresh processes per image for P50/P95, and includes motion, keyboard and directory stress. File data is warm. The JPEGs pair a synthetic pattern and an enlarged coastal photo with their progressive counterparts. The zoom test compares the first sampled paint with the first stable paint after one wheel step. Memory runs omit external paints.
- The job summary shows both measurements and relative changes. Raw CSV and JSON files expire after seven days. Failed validation, a cache or handle limit violation, or a failed build stops the job. Timing and memory shifts on hosted machines are warnings. Review them on a fixed machine before publishing.

x64 与 ARM64 分别下载对应架构的 v1.2.0 便携版，启动前校验压缩包和程序的 SHA-256。只在同一任务内比较相同图片和窗口。两份程序完全相同时，差异反映环境波动。

快测覆盖四张 2400 万像素 JPEG，每项五轮。合成图和放大的海岸照片各有顺序与渐进两种编码。全量增加 PNG、WebP、交互与目录压力测试，每张图用 25 个新进程测启动分位数，文件已有缓存。单格放大分别记录首次采样和采样像素稳定的时间，内存另测。完整数据以 CSV 和 JSON 保留七天。构建、采样校验、缓存或句柄上限检查失败会中止任务。共享机器上的耗时与内存差异会提示复核，发布前需在固定环境复测。

## Regression checks · 多版本回归检查

Run this locally with previously built executables. Work on the same computer and keep the monitor settings fixed. Each metric uses the lowest value across all reference builds in this run. A fresh output directory keeps prior results intact.

使用历史版本和当前候选版，在同一台电脑交错运行。每项指标分别按本轮所有历史版本的最佳成绩比较。输出写入新的目录，保留上次结果。

~~~powershell
python bench/performance.py --baseline stable=path/to/1.1.0.exe --candidate next=target/release/BlinkView.exe --out bench/out/run-01
python bench/regression.py bench/out/run-01
python -B -m unittest discover -s bench -p "test_*.py"
~~~

Use --extra for an additional photo, --samples for a different sample directory, and --motion-runs to increase interaction repetitions. The six generated samples are required. The output includes hashes and sample names. Review them before sharing.

默认每张图启动 25 次，内存单独测 5 次，滚轮与首次操作各 12 次，压力测试各 5 轮。可用 --extra 增加一张照片，--samples 指定样片目录，--motion-runs 增加交互次数。输出仅含文件名、摘要和测量数据，分享前检查文件名。keyboard.csv 供额外诊断，主要交互判定使用 motion.csv。整套回归测试默认在隔离桌面正常绘制。需要复现旧版屏幕外压力测试时，加 --offscreen-stress。单独运行 stress.py 时要加 --desktop 才会在隔离桌面正常绘制。两种结果分开比较。

The full benchmark uses normally positioned windows on an isolated desktop. Use --offscreen-stress only to reproduce older directory runs. Standalone stress.py still needs --desktop for normal window placement. Offscreen windows can skip clipped drawing.

The checker rejects unmatched cases, different sample hashes and mixed viewports. For higher values it resamples paired rounds 1,000 times against the faster baseline. A positive lower 2.5th percentile of the differences triggers a regression and exit code 1. A slower point estimate alone is marked watch. Rerun flagged cases independently before a release. This is a diagnostic, with no multiple-comparison correction.

检查器拒绝缺失轮次、样片摘要不一致或窗口尺寸变化的结果。候选版偏慢时，按轮次成对有放回抽样 1,000 次。与较优基线的差值若在第 2.5 百分位仍为正，标为 regression 并返回退出码 1。单看中位数或 P95 偏高、但结果波动较大时标为 watch。报告保留所有变慢项。小样本和多指标比较都可能误报，发布前应独立复测。

## 新进程与窗口内交互

~~~powershell
$case = 'v1.1.0=target/release/BlinkView.exe'
python bench/motion.py --desktop --exe $case --runs 12 --out bench/out/motion.csv
python bench/startup.py --desktop --trace-only --controls --exe $case --runs 25 --out bench/out/start.csv tests/samples/icon.png tests/samples/lake-24MP-seq.jpg tests/samples/lake-24MP.jpg tests/samples/scroll.png tests/samples/screen-4k.png tests/samples/road.webp
python bench/interaction.py --desktop --trace-only --exe $case --runs 3 --repeat 8 --out bench/out/interaction.csv
python bench/startup.py --desktop --trace-only --settle --exe $case --runs 5 --out bench/out/memory.csv tests/samples/icon.png tests/samples/scroll.png
~~~

重复传入 --exe 标签=路径 即可交错测试多个版本。切换 --renderer gdi,d2d 比较两条绘制路径。使用 --desktop 时，新进程在临时 Windows 桌面的正常窗口位置启动，测试不会切换用户的输入桌面。省略它会得到屏幕外窗口，绘制有可能因裁切而跳过，不应与正常位置的数据混合。

启动脚本每次先读样片并计算 SHA-256，属于文件缓存已预热、进程全新的场景。每个版本、样片和绘制设置先预热一次，再按固定种子打乱顺序。原表记录文件名及摘要，无完整路径。真实照片与源码生成的样片内容不同，跨机器复测需先比对样本散列。

| 启动字段 | 计时区间或内存口径 |
| --- | --- |
| process_ms | 父进程发起启动到 Rust 入口 |
| window_ms | 发起启动到窗口初始化标记 |
| ready_ms | 发起启动到窗口线程获得第一帧像素 |
| entry_ms | Rust 入口到首幅绘制提交 |
| first_ms、full_ms | 发起启动到首幅可辨、最终适窗画面绘制提交 |
| controls_ms | 发起启动到首次完成控件绘制 |
| first_peak_mib | 截至首图提交时采样到的峰值私有提交量，工作线程可能已开始下一次扫描 |
| private_mib、peak_mib | 进程当前私有提交量、截至采样点的峰值私有提交量 |
| working_mib、peak_working_mib | 工作集、截至采样点的峰值工作集 |
| cache_mib | 可淘汰的图像像素容量，包括暂存的上一阅读区域 |

--trace-only 不在渐进预览和清晰画面之间插入额外绘制。默认在最终适窗画面采样内存。指定 --controls 时会等控件也绘制完成。--settle 将采样点延至主图就绪约 800 ms 后。移除 --trace-only 可通过 PrintWindow 对外部 DIB 额外请求一次完整客户区绘制，raster_ms 包含观察者耗时。外部 DIB 与专用显存不在进程私有提交统计内。

交互脚本从发出按键开始计时。reader 是按 W 到首个细节区域提交。bottom 和 home 依次跳到末尾和开头，每轮首次跳到底部需读取新区域。rotate 是顺时针旋转。next、back、return 对照首次切换和往返命中。不要把命中与首次访问等同。

Since 1.1.0, GDI can submit the photo and its controls in two consecutive paints. Use --trace-only --controls to record both paints on builds from 1.1.0 onward. Omit --controls when comparing older builds. The motion test requires the controls event as well. Keep first image, full image and controls timing separate.

从 1.1.0 开始，GDI 可先绘制照片，下一次绘制补齐控件。同时指定 --trace-only 和 --controls 可记录两次绘制。比较更早的版本时请移除 --controls。首图、完整图与控件时间分别报告。

motion 需要 1.1.0 或更新版本。first-next 在第一张图提交后立即按右键翻图，first-width 在目录就绪后按 W。zoom-jpeg 和 zoom-png 发送一个滚轮刻度，zoom-burst 连发四次。scroll 在适宽模式下发送一次六格滚轮消息，让画面移出已解码区域。response_ms 从输入到目标图片或清晰细节提交，total_ms 从进程启动算起，包含脚本等待时间。滚轮场景会先等窗口稳定 160 ms，比较时请看 response_ms。

For v1.1.0 and later, reading.py --desktop checks both detail and map_text on a wide GDI window. For a complete fit-width timing, take the later of those two events after W. Older builds draw the map with the frame. No separate map event is expected on Direct2D or when the panel is hidden.

从 1.1.0 起，reading.py --desktop 在足够宽的 GDI 窗口下检查清晰画面 detail 和导航文字 map_text。评估适宽全部完成的耗时，取按 W 后两个事件中较晚的时间。旧版导航栏随画面一起绘制。Direct2D 和隐藏导航栏的窗口没有独立的文字事件。

BLINKVIEW_TRACE 仅在测试时启用，程序通过标准输出管道发送 QPC 时间戳和内存计数。没有常驻采集。GDI 路径在 GdiFlush 后打点，时间不包含资源管理器分派、显示器刷新或光学检测。按样片与版本分别取 P50 中位数及最近秩 P95，不删除长尾。

### Complex JPEGs · 复杂 JPEG

The full x64 comparison also records `detail.csv`. A 28-scan coastal photo and two 24 MP noise images (quality 88, sequential and progressive) exercise the paths used when the fit buffer cannot retain enough detail. The driver waits 160 ms after the image, controls and directory are ready, sends one +120 wheel event, then waits for the viewer's detail paint. The timer excludes the wait before input. Each pair gets a warmup and ten alternating trials. No screen reads are involved. The peak includes startup. Private memory and the working set are recorded at the detail paint.

x64 全量测试另存 `detail.csv`，覆盖 28 轮扫描的海岸照片，以及两张 2400 万像素的随机噪点图（质量 88，顺序和渐进各一张）。图片、控件和目录就绪后等 160 毫秒，发送一次 +120 滚轮消息，从发出消息计时到程序绘制清晰细节。预热后交错测十轮，不读取屏幕像素，峰值包含启动，私有内存和工作集取细节绘制时的读数。这里的耗时和下方按采样像素判断的稳定时间分开看。

### One wheel step · JPEG 单格放大

Use a large, textured JPEG with the default wheel action. Run the paint and memory passes separately. Each pass starts a new process per trial and discards the warmup. Choose a fresh output path for each run.

请用有明显纹理的大图和默认滚轮设置。每次测量都启动独立进程，预热样本不计入结果。画面和内存分两轮测量，每轮使用新的输出路径。

```powershell
python bench/zoom.py --desktop --exe $case --runs 12 --out bench/out/zoom.csv tests/samples/lake-24MP-seq.jpg
python bench/zoom.py --desktop --exe $case --runs 9 --memory --out bench/out/zoom-memory.csv tests/samples/lake-24MP-seq.jpg
```

Repeat `--exe label=path` to alternate builds. The paint pass sends one +120 wheel message, reads nine rows from each client print for 250 ms and checks again at the settled event. The first sample that matches every later sample defines `stable_ms`. It includes the cost of printing. It cannot measure physical monitor latency or prove equality outside the sampled rows. The memory pass posts one message without any prints and reads private commit and its process peak at the settled event.

可重复传入 `--exe 标签=路径` 交替运行多个版本。画面测试同步发送一格滚轮输入，在 250 毫秒内多次绘制客户区并取九行像素，到稳定采样点再检查一次。从第一次与后续采样都一致的画面计算 `stable_ms`，含外部绘制开销，无法推断显示器实际延迟或其他行的像素。内存测试只投递一格滚轮输入，等到稳定采样点读取进程私有提交量与峰值。

## Windows x64 heap diagnostics · 堆内存专项

The `experiment/x64-heap` workflow builds an instrumented candidate and a separate,
instrumented copy of the pinned v1.2.0 source. It never packages either executable.
The `heap-probe` feature is off by default. Use it only on a disposable benchmark
build. With the normal x64 build prerequisites installed, run in a clean checkout:

~~~powershell
./scripts/reproduce.ps1 -Epoch 1798586510 -HeapProbe -Zig zig.exe
python -B bench/heap.py target/release/BlinkView.exe --desktop --out bench/out/heap
~~~

Each build runs a small PNG control and a mixed album in separate processes. Compare
the first and last five post-eviction snapshots within each process. Check the
corpus digest and dimensions before comparing runs. `live_bytes` includes Rust
allocations. `small_bytes` covers 256–511 B blocks, while `exact256` counts
only 256 B blocks. `summary_gap` is the sum of absolute differences between two
successive Windows heap measurements. Nonzero values can occur during concurrent
allocations. A passing job verifies trace completeness. It cannot prove absence
of leaks.

此工作流只在实验分支运行。两版使用相同探针，分别运行小 PNG 对照和混合相册。每组记录空闲、自动回收和恢复翻图三个时点。先核对素材摘要和窗口尺寸，再比较各进程回收后最早与最后 5 次的中位数。系统堆在用量已包含 Rust 分配，不能重复相加。探针会暂停堆操作，结果不用于比较速度。仅保留计数、大小和校验摘要，不上传图片、内存地址或程序。
