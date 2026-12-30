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
python bench/reading.py $exe
python bench/preferences.py $exe
python bench/stress.py $exe
~~~

- smoke 生成编号图片，核对连翻后窗口标题、颜色、损坏文件、胶片条、旋转、渐进解码、读取细节、加载时退出与原图散列。硬件不可用会回落到 GDI，实际路径以输出的 gpu 值为准。
- controls 覆盖中文和深层路径、透明背景、双击、旋转、窗口尺寸、多选、F5 和修复后的坏图。reading 检查八种方向、拖动导览、底部最后一行以及工具栏隐现，需要宽度足够显示导览的窗口。
- preferences 在独立临时目录中验证设置的保存、取消、损坏恢复、写入失败、最小窗口和滚轮操作。
- stress 用临时目录和少量不同内容的 PNG 创建 10,000 个文件名，其中大部分为硬链接。逐张确认 500 次切图，再交替发送 10 轮快速前进和后退，比较窗口资源数量，检查缓存和空闲回收。它测量目录与调度压力，不能代表一万张互不相同的大图。

To alternate two builds on one directory, use the same 20 MiB cache budget in both. 目录压力测试可以在同一个临时目录交替运行两个版本。两个版本均需符合 20 MiB 缓存上限。

~~~powershell
python bench/stress.py $exe --baseline path/to/BlinkView-v1.1.0.exe --runs 3
~~~

## 新进程与窗口内交互

~~~powershell
$case = 'v1.1.1=target/release/BlinkView.exe'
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
| private_mib、peak_mib | 进程当前私有提交量、截至采样点的峰值私有提交量 |
| working_mib、peak_working_mib | 工作集、截至采样点的峰值工作集 |
| cache_mib | 可淘汰的图像像素容量，包括暂存的上一阅读区域 |

--trace-only 不在渐进预览和清晰画面之间插入额外绘制。默认在最终适窗画面采样内存。指定 --controls 时会等控件也绘制完成。--settle 将采样点延至主图就绪约 800 ms 后。移除 --trace-only 可通过 PrintWindow 对外部 DIB 额外请求一次完整客户区绘制，raster_ms 包含观察者耗时。外部 DIB 与专用显存不在进程私有提交统计内。

交互脚本从发出按键开始计时。reader 是按 W 到首个细节区域提交。bottom 和 home 依次跳到末尾和开头，每轮首次跳到底部需读取新区域。rotate 是顺时针旋转。next、back、return 对照首次切换和往返命中。不要把命中与首次访问等同。

Since 1.0.4, GDI can submit the photo and its controls in two consecutive paints. Use --trace-only --controls to record both paints on builds from 1.0.4 onward. Omit --controls when comparing older builds. The motion test requires the controls event as well. Keep first image, full image and controls timing separate.

从 1.0.4 开始，GDI 可先绘制照片，下一次绘制补齐控件。同时指定 --trace-only 和 --controls 可记录两次绘制。比较更早的版本时请移除 --controls。首图、完整图与控件时间分别报告。

motion 需要 1.0.4 或更新版本。first-next 在第一张图提交后立即按右键翻图，first-width 在目录就绪后按 W。zoom-jpeg 和 zoom-png 发送一个滚轮刻度，zoom-burst 连发四次。scroll 在适宽模式下发送一次六格滚轮消息，让画面移出已解码区域。response_ms 从输入到目标图片或清晰细节提交，total_ms 从进程启动算起，包含脚本等待时间。滚轮场景会先等窗口稳定 160 ms，比较时请看 response_ms。

BLINKVIEW_TRACE 仅在测试时启用，程序通过标准输出管道发送 QPC 时间戳和内存计数。没有常驻采集。GDI 路径在 GdiFlush 后打点，时间不包含资源管理器分派、显示器刷新或光学检测。按样片与版本分别取 P50 中位数及最近秩 P95，不删除长尾。
