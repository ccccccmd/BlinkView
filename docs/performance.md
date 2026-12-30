# BlinkView 1.1.0 performance · 性能实测

Windows 11 x64 build 22621.4317, Intel Core i7-1360P, 125% scaling, 1575 × 897 client area. Rust 1.101.0 GNU release build, default GDI renderer. Results describe this computer, viewport and set of images.

## New processes with warm files · 文件缓存预热后启动新进程

| Image · 图片 | Pixels · 尺寸 | First P50 ms | First P95 ms | Fit P50 ms | Fit P95 ms | Private MiB | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| JPEG · 照片 | 2250 × 1350 | 64.82 | 84.32 | 64.82 | 84.32 | 9.21 | 15.52 |
| WebP · 色块 | 960 × 720 | 49.34 | 60.33 | 49.34 | 60.33 | 7.32 | 7.32 |
| PNG · 4K | 3840 × 2160 | 63.26 | 77.48 | 63.26 | 77.48 | 8.24 | 8.24 |
| PNG · 长图 | 1280 × 16000 | 80.24 | 99.51 | 80.24 | 99.51 | 4.92 | 4.92 |
| Baseline JPEG · 顺序 | 6000 × 4000 | 77.94 | 87.77 | 77.94 | 87.77 | 7.02 | 7.02 |
| Progressive JPEG · 渐进 | 6000 × 4000 | 53.11 | 84.56 | 164.64 | 201.77 | 7.22 | 75.66 |
| PNG · 图标 | 192 × 192 | 42.12 | 55.89 | 42.12 | 55.89 | 4.80 | 4.80 |

The [startup harness](../bench/startup.py) alternated v1.0.3 and v1.1.0 on an isolated desktop, warming the file before each launch. One warm-up per case preceded 25 timed launches and five separate memory runs per version. The table shows v1.1.0. Only the 2250 × 1350 JPEG is a photograph. The other six are generated patterns from the [build](../BUILD.md).

Timing starts before process creation and ends on drawing submission. First includes a preview if available. Fit includes all the time to the final window-sized image. P95 is the 24th ordered sample. Private is median private commit about 800 ms after Fit. Peak is the median of process peaks up to that point. Neither includes dedicated GPU memory. The 20 MiB limit applies only to the neighbor and thumbnail caches.

在隔离桌面上交替测试两个版本。每张图先预热，再各启动 25 次，另测 5 次内存。表中列出 v1.1.0 的结果。只有第一张是实拍照片，其余六张是构建时生成的测试图。计时从创建进程前开始，到提交首幅画面或最终适窗画面为止。P50 为中位数，P95 取升序第 24 次。最后两列分别为适窗画面提交约 800 毫秒后的私有提交量中位数，以及截至采样时的峰值中位数。20 MiB 只限制相邻图片和缩略图缓存。

File Explorer dispatch, cold disk reads, desktop composition and display latency are excluded. Try [your own images](../bench/README.md) before comparing machines.

以上数字不含资源管理器分派、冷盘读取、桌面合成和显示器延迟。换用其他电脑、窗口或图片后，结果会变。

## Compared with v1.0.3 · 与上个正式版对比

On the progressive 24 MP JPEG, median first frame fell from 68.16 to 53.11 ms. Median fit changed little (165.17 to 164.64 ms). Fit P95 rose from 187.00 to 201.77 ms. In a separate 75-launch run per version, fit P95 was 177.69 and 180.46 ms respectively. Both runs include all timed samples.

2400 万像素渐进式 JPEG 的首幅画面中位数从 68.16 降至 53.11 毫秒。完整适窗画面的中位数接近，分别为 165.17 和 164.64 毫秒。较慢的几次仍需改进，完整画面的 P95 从 187.00 升至 201.77 毫秒。另做的每版 75 次复测中，P95 分别为 177.69 和 180.46 毫秒。两轮均保留全部计时样本。

For one [wheel step](../bench/zoom.py) on the baseline 24 MP JPEG, median time to stable sampled pixels fell from 12.87 to 9.43 ms over 12 trials. Private commit fell from 10.83 to 7.07 MiB in nine separate runs. The paint probe includes the cost of printing the client area. It checks nine scanlines, not the physical screen.

对 2400 万像素顺序 JPEG 放大一格，12 次测量中采样像素稳定的中位时间从 12.87 降至 9.43 毫秒。另测 9 次，私有提交量中位数从 10.83 降至 7.07 MiB。测试抽取九行像素，耗时含窗口绘制采样，不代表显示器实际刷新时间。

## Navigation stress · 连续翻图

One [stress run](../bench/stress.py) used 10,000 hard links to a small set of PNGs. With a normally positioned window on an isolated desktop, 500 sequential changes took 2.26 seconds. Cache use peaked at 4.93 MiB. After idle trimming, private commit was 6.11 MiB.

本次在隔离桌面上正常显示窗口，用少量 PNG 的硬链接生成一万个文件名。连续翻图 500 次耗时 2.26 秒，缓存峰值为 4.93 MiB。空闲回收后私有提交量为 6.11 MiB。该场景主要测量目录浏览和缓存回收，解码一万张不同的大图需要另测。
