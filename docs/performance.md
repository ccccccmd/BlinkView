# BlinkView 1.0.1 performance · 性能实测

Windows 11 x64 build 22621.4317, Intel Core i7-1360P, 1920 × 1080 at 125%, 1575 × 897 client area. Release build with Rust 1.101.0 GNU. Default GDI renderer. Results describe this machine and these images.

## New processes with warm files · 文件缓存预热后启动新进程

| Image · 图片 | Pixels · 尺寸 | First P50 ms | First P95 ms | Fit P50 ms | Private MiB | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| JPEG · 日常照片 | 2250 × 1350 | 72.37 | 98.35 | 81.66 | 9.42 | 17.95 |
| WebP · 风景照片 | 2400 × 1234 | 65.74 | 101.06 | 65.74 | 9.79 | 9.79 |
| PNG · 4K 截图 | 3840 × 2160 | 75.72 | 106.18 | 75.72 | 9.68 | 9.68 |
| PNG · 长截图 | 1280 × 16000 | 95.50 | 128.24 | 95.50 | 5.02 | 5.02 |
| Baseline JPEG · 顺序 | 6000 × 4000 | 101.16 | 130.03 | 101.16 | 10.60 | 10.60 |
| Progressive JPEG · 渐进 | 6000 × 4000 | 69.38 | 97.98 | 256.99 | 10.91 | 81.45 |
| PNG · 图标 | 192 × 192 | 55.91 | 91.80 | 55.91 | 4.94 | 4.94 |

The [startup harness](../bench/startup.py) reads each file before creating a new process on a separate Windows desktop. One warm-up per image precedes 25 timed launches. QPC timing starts immediately before process creation. First is the first identifiable frame. Fit is the final window-sized image. Both stop on drawing submission after GdiFlush. P95 is the 24th ordered sample. No measurements were discarded.

Memory is a separate set of five launches per image. The two memory columns show median private committed memory around 800 ms after the fitted frame, and median peak private commit up to that sample. They exclude dedicated GPU memory. A 32 MiB cache allowance is only one part of the process footprint.

每张图先预热一次，再计时 25 次。计时从创建进程前开始，到首幅可辨画面或最终适窗画面提交绘制结束。P50 为中位数，P95 取升序第 24 次。内存另测 5 次，在最终适窗画面提交后约 800 毫秒采样。最后两列分别为此时的私有提交量中位数和截至采样时的峰值中位数。

These results exclude File Explorer dispatch, cold storage reads, desktop composition and display latency. Use [your own images](../bench/README.md) before comparing machines. The generated fixtures exercise the same code paths with different image content.

这里不含资源管理器分派、冷盘读取、桌面合成和屏幕刷新。换机器或换图后数字会变。仓库生成的合成样片用于功能验证，复测时请记录样片内容与尺寸。

## Navigation stress · 连续翻图

The [stress test](../bench/stress.py) created 10,000 filenames using hard links to a small set of PNGs. On this run, 500 sequential changes took 3.63 seconds. GDI and USER object counts were 13 and 11 before and after navigation. Cache usage peaked at 28.76 MiB. After the idle trim, private memory was 4.47 MiB.

本轮使用少量 PNG 的硬链接构造一万个文件名，连续切换 500 次耗时 3.63 秒。前后 GDI、USER 对象分别保持在 13、11。该项测量目录扫描、切换调度和缓存回收，无法代表解码一万张不同大图的开销。
