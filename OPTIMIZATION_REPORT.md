# HasteClip 性能优化报告

日期：2026-12-24　测试机：Windows 11（10.0.26300），Ryzen 7 7800X3D / 8 逻辑核，30.8 GB RAM，AMD Radeon RX 6800 XT（驱动 32.0.21045.35002），主屏 2560×1440 @ 280 Hz。

## 平台状态

Windows: 已完成 —— 修改了 Windows 硬件编码器配置；release 构建成功；用真实 HasteClip 进程和自建 GPU 高负载探针做了优化前/后实测。
macOS: 未修改 —— 本次定位到的是 Windows Media Foundation / AMD VCN 硬件编码路径；本机无法构建或运行 macOS。
Linux: 未修改 —— 本次定位到的是 Windows Media Foundation / AMD VCN 硬件编码路径；本机无法构建或运行 Linux。

## 结果摘要

| 场景 / 指标 | 优化前 | 第一轮：只改代码，仍 120 fps | 最终：代码 + 应用 60 fps 档位 |
| --- | ---: | ---: | ---: |
| 空闲回放：HasteClip 进程 GPU 各引擎合计 | 64.5% | 60.2% | **32.2%**（实际保存设置运行） |
| 空闲回放：Video Codec 1（VCN 编码引擎） | 58.6% | 54.8% | **28.1%** |
| GPU 满载游戏探针并行时：HasteClip GPU 合计 | 60.6% | 56.1% | **27.5%** |
| GPU 满载游戏探针并行时：HasteClip VCN | 58.6% | 54.0% | **26.5%** |
| 探针实际显示帧率（PresentMon） | 264.4 fps | 265.2 fps | **267.2 fps** |
| 探针帧间隔 P95（PresentMon） | 7.14 ms | 7.14 ms | **3.62 ms** |
| 探针帧间隔 P99（PresentMon） | 7.16 ms | 7.16 ms | 7.16 ms |

对照组：同一个探针、同一负载，**完全不运行 HasteClip** 时为 272.1 fps，帧间隔 P50/P95/P99 = 3.57 / 3.60 / 7.15 ms，探针 3D 引擎利用率 94.1%。

结论：

1. 用户看到的“占用接近 70%”在本机上对应的是 **GPU**，不是 CPU 或内存。基线时空闲回放已经让 HasteClip 的 Video Codec 1 引擎忙约 59%，进程 CPU 只有约 1% 整机占用（≈0.1 个逻辑核），120 秒回放缓冲约占 1.47 GB 私有内存（110 Mbps × 120 s ≈ 1.65 GB，接近预期，不是泄漏）。
2. 第一轮修复了“高性能防丢帧”模式的一处反向配置：该模式原本关闭低延迟编码，实测反而提高 VCN 占用和编码器持帧时间。修复后空闲 GPU 合计 64.5%→60.2%，VCN 58.6%→54.8%，持帧时间几乎减半；但 120 fps + 1440p 时编码负载仍接近硬件能力上限，帧间隔 P95 没有恢复。
3. 第二轮不改代码，而是把在最终版本上实测收益最大的 **输出帧率 120→60 fps** 应用到实际保存设置（分辨率、码率、编码器不变）。最终 GPU 合计/编码引擎约减半，VCN 58.6%→26.5%（并行高负载下），探针 P95 从 7.14 ms 恢复到 3.62 ms（无 HasteClip 为 3.60 ms），平均显示帧率从 264.4 恢复到 267.2 fps（无 HasteClip 272.1）。代价是回放录制从 120 fps 降到 60 fps；这是明确的质量/性能取舍，可用备份还原。
4. 本报告的游戏负载是自建的 GPU 满载探针，不是用户实际玩的某款游戏；数值证明本机这条 GPU 编码瓶颈及改动效果，但不能替代具体游戏里的主观/实测帧率。探针源码与原始 CSV/日志都在 `performance/`。

## 1. 测试方法

- **真实应用**：运行 `target/release/hasteclip.exe`；优化前是同一份源码构建的 release 版。设置来自用户 `%APPDATA%\hasteclip\settings.json` 的副本：120 fps、1440p、110 Mbps、H.264 硬件编码、HighPerformance、120 s 内存回放、桌面音频（排除 HasteClip 自身声音）。除注明外，设置类实验通过 `HASTECLIP_SETTINGS=<副本>` 启动测试实例，不写入用户设置。
- **GPU / CPU / 内存**：`performance/measure.ps1` 每秒左右采样：`Get-Process.TotalProcessorTime` 差分 / 8 逻辑核；WMI `Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine` 按 PID + 引擎类型分类求和；工作集、私有字节。
- **实际显示帧率**：PresentMon 2.6.1（`performance/tools/PresentMon.exe`）采集探针窗口，统计稳定段 `MsBetweenDisplayChange` 的 P50/P95/P99 和平均显示帧率。没有只看代码里的 Present 调用次数。
- **游戏负载探针**：`crates/capture/examples/gpu_load.rs`。在 RX 6800 XT 上创建一个 2560×1440 无边框窗口，以显示刷新率 280 Hz 同步，每帧绘制 `LOAD` 次全屏着色（每次 `Draw` 都重新着色整屏）。`LOAD=2200` 时探针单独占 GPU 3D 引擎约 94%、显示 272 fps，加入 HasteClip 的影响能稳定测出来。`LOAD`、`SECS` 由环境变量传入；`performance/game-test.ps1` 负责同时启动探针、HasteClip、PresentMon 并汇总。
- **HasteClip 自己的证据**：应用日志里的 `encode:` 行给出编码器持帧时间、VCN 排队、转换缓存、丢帧计数；`frame timing:` 行给出 WGC 实际送到应用的“game showed … pictures/s”。原始日志在 `performance/raw/`。

复现入口（工作目录为工程根）：

```powershell
# 空闲回放：HasteClip 隔离设置 + GPU 计数
.\performance\run-variant.ps1 -Label r1_idle -Settings .\performance\settings\clone.json -WarmupSeconds 8 -MeasureSeconds 15

# GPU 满载探针 + HasteClip + PresentMon
.\performance\game-test.ps1 -Label game_r1_fps60_pm -Settings .\performance\settings\fps60.json -Load 2200 -Seconds 15
```

## 2. 基线：高占用到底来自哪里

### 2.1 空闲桌面、仅开启回放（120 fps / 1440p / 110 Mbps）

| 指标 | 稳定值 |
| --- | ---: |
| HasteClip GPU 各引擎合计 | 64–65% |
| Video Codec 1（硬件编码） | 58–59% |
| 3D 引擎（含界面、捕获转换） | 约 6% |
| 进程 CPU（折算整机 8 核） | 约 1–1.5%，即约 0.08–0.12 核 |
| 工作集 / 私有内存（运行约 2 分钟） | 约 0.85 GB / 1.47 GB |
| 回放采集编码 | 600 帧 / 5 s，跳过 0 帧 |

内存的 1.47 GB 与 120 s × 110 Mbps ≈ 1.65 GB 的编码回放包大小相近，观察时已停止增长，符合设计；CPU 也不是主要开销。**唯一接近用户所说 70% 的是 GPU 引擎合计**，其中 Video Codec 1 单调占绝对大头。任务管理器在 AMD 上会把 VCN 编码显示为 Video Codec / 3D 等引擎，`video codec` 计数与编码 fps 强相关。

### 2.2 对照实验：改什么会动 VCN

以下全是优化前二进制、空闲桌面 120 s 回放设置下的每秒采样平均值；每项只改一个设置：

| 设置 | GPU 合计 | Video Codec 1 | 3D | 说明 |
| --- | ---: | ---: | ---: | --- |
| 原设置：120 fps / 1440p / 110 Mbps / HighPerformance | 64.5% | 58.6% | 5.9% | 基线 |
| 帧率 120→60 fps | 41.2% | 37.2% | 4.0% | VCN 约 −37% |
| 分辨率 1440p→1080p | 45.4% | 39.8% | 5.6% | 像素数降到 56%，编码也降 |
| 码率 110→40 Mbps | 64.2% | 58.5% | 5.7% | **基本不变**，不是码率/带宽问题 |
| 编码模式 HighPerformance→Balanced | 59.5% | 54.1% | 5.4% | 低延迟反而更省 GPU |

这说明固定成本在硬件编码器的逐帧/逐像素处理：降低码率没有用；降分辨率或降帧率可以直接减少编码工作量。高码率带来画质但不该被误认为 VCN 占用的主因。

### 2.3 GPU 满载游戏探针下：优化前的实际影响

| 场景 | 实际显示 fps | 帧间隔 P50 | P95 | P99 | HasteClip GPU 合计 | HasteClip VCN | HasteClip 日志“game showed” |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 不运行 HasteClip | 272.1 | 3.57 ms | 3.60 ms | 7.15 ms | – | – | – |
| 优化前，120 fps 回放 | 264.4 | 3.57 ms | 7.14 ms | 7.16 ms | 60.6% | 58.6% | 约 180 pictures/s |
| 优化前，Balanced 低延迟 | 264.7 | 3.57 ms | 7.14 ms | 7.16 ms | 55.8% | 53.8% | 约 189 pictures/s |
| 优化前，60 fps 回放 | 266.3 | 3.57 ms | 7.13 ms | 7.16 ms | 41.5% | 40.5% | – |
| 优化前，1080p / 120 fps | 264.3 | 3.57 ms | 7.14 ms | 7.16 ms | 44.2% | 41.6% | – |
| 优化前，720p / 30 fps | 268.9 | 3.57 ms | 3.60 ms | 7.16 ms | 15.2% | 14.3% | – |

关键观察：

- 原设置让探针平均显示帧率下降约 7.7 fps（−2.8%），**更重要的是 P95 帧间隔从 3.60 ms 翻倍到 7.14 ms**；即每 280 Hz 的两次刷新间隔里经常多等一个 vblank，表现为可见的卡顿/不跟手。P99 在有无 HasteClip 时都约为 7.15 ms，这是 280 Hz 刷新量化的正常尾部，不是新增问题。
- HasteClip 自己的日志显示，GPU 满载时 WGC 只把约 180 张新画面/s 送到应用（对照无 HasteClip 时探针实际显示 272 fps），即它一方面让游戏少 2.8% 平均帧，另一方面自己的捕获新鲜度也受损。
- 仅把 Balanced 打开（更小的队列 + 低延迟）GPU 已从 60.6% 降到 55.8%，说明原 HighPerformance 的“关闭低延迟”部分起反作用。这正是第一轮代码修复的切入点。
- 要在这个 280 Hz 满载探针上把 P95 真正恢复到 3.6 ms，编码负载必须压到很低：优化前只有 720p/30fps（VCN 14.3%）做到，1080p/120fps 或 60fps/1440p 的 VCN 仍约 40%，P95 仍为 7.1 ms。低延迟修复后 60fps/1440p 的 VCN 降到 26.5%，也达到了恢复 P95 的阈值，见第 4 节。

### 2.4 排除掉的猜测（都做了实测，不再重复走）

- 码率从 110→40 Mbps：VCN 58.5% 对 58.6%，无效。
- 限制 H.264 参考帧为 1（`AVEncVideoMaxNumRefFrame=1`）、GOP 放大到 4 秒、开 `AVEncCommonRealTime`、CBR：空闲 VCN 58.3–59.6%，都没改善；CBR 还让内存增长更快。
- 关掉 HasteClip 抬高的 GPU 优先级（`HASTECLIP_NO_GPU_PRIORITY=1`）：满载探针 235.3→235.6 fps，无差别；从外部把 HasteClip GPU 调度类降到 BELOW_NORMAL：265.2 fps，无差别。
- 关掉 MMCSS Capture 线程优先级（`HASTECLIP_NO_MMCSS=1`）：264.9 fps 对基线 264.4，无差别。
- 换 Desktop Duplication 捕获：261.1 fps，比 WGC 的 264.4 更差，不能解决。
- 换软件 H.264 编码（1440p/120）：VCN 降到 0，但 CPU 编码拖累探针到 256.5 fps，更差。

因此没有采纳上述改动；它们不适合作为默认路径。

## 3. 第一轮（代码修复）：让“高性能防丢帧”保留低延迟编码

### 问题与证据

`EncodePerf::HighPerformance` 原来在 `configure_hardware` 里跳过 `MF_LOW_LATENCY`，并在 `configure` 中把 `CODECAPI_AVLowLatencyMode` 设为 false；文档说这是为了关闭严格单帧锁步、扩大队列来防丢帧。但本机测量：

- 同样 120 fps/1440p/110 Mbps，低延迟的 Balanced 模式比 HighPerformance 少用 VCN：54.1% vs 58.6%，GPU 合计 59.5% vs 64.5%。
- HasteClip 日志：Baseline/HighPerformance 编码器平均持帧约 9.0–9.2 ms、最大约 21–25 ms；Balanced 低延迟约 6.1–6.5 ms、最大约 13 ms。低延迟并没有拖慢编码吞吐，反而让帧更早释放。
- Balanced 在 GPU 满载游戏中同样没有跳帧；更大的输入队列才是它防突发丢帧的部分，关闭低延迟是可剥离的负优化。

### 修改

- `crates/capture/src/win/encode.rs`：`configure_hardware` 中，对所有非 export 的异步硬件编码会话设置 `MF_LOW_LATENCY=1`（包括 HighPerformance）；`configure` 中 `CODECAPI_AVLowLatencyMode` 同样改为对所有非 export 录制开启。保留高吞吐模式更长的输入队列（120 fps 时 40 个等待位）与速度优先设置。
- `crates/capture/src/lib.rs`：更新 `EncodePerf::HighPerformance` 的注释，不再声称关闭低延迟。
- `crates/app/src/settings_ui.rs`：更新“编码性能模式”提示文案，与行为一致。
- 只影响 Windows 异步硬件编码路径；其它平台和编码器配置未动。

### 优化后实测（同一 release 工程、同一设置副本、同一探针）

| 指标 | 优化前 | 第一轮后 | 变化 |
| --- | ---: | ---: | ---: |
| 空闲 GPU 合计（120 fps） | 64.5% | 60.2% | −4.3 个百分点，−6.7% |
| 空闲 VCN（120 fps） | 58.6% | 54.8% | −3.8 个百分点，−6.5% |
| 空闲编码器持帧 avg / max | 约 9.0 / 21.8 ms | 约 6.1 / 15.4 ms | avg −32%，max −29% |
| 空闲编码帧数 / 丢帧 | 601 / 0 | 601 / 0 | 功能不变 |
| GPU 满载时 HasteClip GPU 合计 | 60.6% | 56.1% | −4.5 个百分点，−7.4% |
| GPU 满载时 HasteClip VCN | 58.6% | 54.0% | −4.6 个百分点，−7.8% |
| GPU 满载时编码器持帧 avg / max | 约 11.2 / 21.4 ms | 约 6.5 / 13.4 ms | avg −42%，max −37% |
| GPU 满载时 HasteClip 日志“game showed” | 约 180–181 pictures/s | 约 194–197 pictures/s | 约 +8%，捕获新鲜度提升 |
| 探针实际显示 fps | 264.4 | 265.2 | +0.8（约在运行波动内，不能单独算显著提升） |
| 探针帧间隔 P95 | 7.14 ms | 7.14 ms | 未改善 |

判定：第一轮是**真实的 GPU 占用与编码延迟优化**，且没有用画质换性能。但 120 fps/1440p 时 VCN 仍有 54–55%，GPU 竞争导致的高负载帧间隔尖峰仍在，不能宣称已解决玩家体感的卡顿。第一轮的原始数据：`performance/raw/baseline_clone.*`、`performance/raw/r1_idle.*`、`performance/raw/game_baseline_pm.*`、`performance/raw/game_r1_load2200_pm.*`。

## 4. 第二轮（配置取舍，基于第一轮后的最终版本重新实测）：120→60 fps

第一轮代码让低帧率档位的能效明显变好，因此在最终二进制上重新测了可选档位（设置副本，空闲 1440p/110 Mbps/硬件 H264/HighPerformance）：

| 配置（最终代码） | 空闲 GPU 合计 | 空闲 VCN | GPU 满载时 HasteClip GPU | 探针实际显示 fps | 探针 P95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 120 fps / 1440p | 60.2% | 54.8% | 56.1% | 265.2 | 7.14 ms |
| 90 fps / 1440p | 45.0% | 40.1% | 42.1% | 266.5 | 7.13 ms |
| **60 fps / 1440p** | **31.8%** | **27.5%** | **27.5%** | **267.2** | **3.62 ms** |
| 60 fps / 1080p | 21.8% | 17.7% | 未单独测 | 未单独测 | 未单独测 |
| 30 fps / 720p | 7.9% | 5.0% | 未单独测 | 未单独测 | 未单独测 |

90 fps 虽然平均 GPU 降低，但满载时 P95 仍 7.13 ms，接近饱和时不够；60 fps 这一档在最终代码上的 VCN 26.5%、P95 3.62 ms，是“保留 1440p 清晰度、只降时间分辨率”中性价比最好的折中点。因此把**实际用户设置**的 `fps` 从 120 改为 60（其它设置不动）；之后不带任何测试环境变量重新启动最终 `target/release/hasteclip.exe`，实测：空闲 GPU 合计 32.2%、VCN 28.1%、3D 4.1%、CPU 1.03%（整机 8 核归一），确认保存设置生效且回放自动启动，日志 300 帧/5 s、丢 0 帧。

最终相对最初基线（优化前，120 fps）：

- 空闲 GPU 合计 64.5%→32.2%（约 −50%）；VCN 58.6%→28.1%（约 −52%）。
- GPU 满载游戏探针时 HasteClip GPU 60.6%→27.5%（约 −55%）；VCN 58.6%→26.5%（约 −55%）。
- 探针实际显示帧率 264.4→267.2 fps（+2.8 fps）；P95 帧间隔 7.14→3.62 ms（−49%），已基本回到无 HasteClip 的 3.60 ms；离无 HasteClip 的 272.1 fps 仍有 4.9 fps（约 1.8%）残差。
- CPU 优化前后都在整机约 1% 左右（0.1 核），不是本次瓶颈；内存不是这次优化的目标，模型仍是“码率 × 回放秒数”的有界缓冲，没有发现泄漏。
- 代价：录像/回放从 120 fps 降到 60 fps（分辨率仍 1440p，码率仍 110 Mbps，编码器仍硬件 H.264）。这会影响高速游戏画面的时间平滑度，用户若更看重 120 fps 录像，可把设置改回 120 fps：文件 `performance/settings_backup_before_optimization.json` 是改动前实际设置的完整备份，复制回 `%APPDATA%\hasteclip\settings.json` 即可；代码修复仍保留，会得到第一轮表中的 120 fps 数据（GPU 约 60%，帧间隔 P95 未恢复）。

第二轮原始数据：`performance/raw/r1_idle_fps60.*`、`performance/raw/game_r1_fps60_pm.*`、`performance/raw/final_actual_saved_idle.*`、`performance/raw/game_nocapture_load2200_pm.*`。

## 5. 复测注意事项与后续

- 该负载是 RX 6800 XT 上让 GPU 3D 引擎跑到约 94% 的合成探针；真实游戏还受 CPU、内存带宽、游戏引擎、反作弊 hook、游戏自身帧率上限影响，应在实际常玩的游戏中用同一录制设置再确认。
- 本工程 `cargo test -p capture --lib` 的测试构建在本次改动前就编译失败：6 处旧测试的 `EncodeSettings { ... }` 漏写 `buffer_mode` 字段，本次未顺手改产品逻辑之外的陈旧测试夹具；release 二进制 `cargo build --release --bin hasteclip` 成功且实际运行验证通过。
- 后续若还想在保持 120 fps/1440p 的前提下消除帧间隔尖峰，硬件 VCN 在 1440p120 的固定逐帧成本需要绕开（例如 iGPU/独显异构编码、或更激进的软件编码调度）；本次的同机实测不支持通过降码率、改 GOP/参考帧、关 GPU 优先级或改捕获方式取得足够收益，因此没有把未经实测有效的改动塞进代码。

## 6. 改动/证据文件索引

- 产品修改：`crates/capture/src/win/encode.rs`、`crates/capture/src/lib.rs`、`crates/app/src/settings_ui.rs`。
- 最终程序：`target/release/hasteclip.exe`（release、thin LTO、codegen-units=1），71,544,320 字节，SHA-256 `8074171EAA8BEE400A6BA3D5CA8F845EFA40E2068950BC09196D022767AF90B1`。最终清理警告后的二进制已用实际保存设置重新启动复测：GPU 合计 32.1%、VCN 28.1%、3D 4.0%、CPU 1.01%、300 帧/5 s、丢帧 0；目前以 PID 16260 运行。
- 原始测量 CSV/JSON/日志/PresentMon：`performance/raw/`。
- 测量脚本：`performance/measure.ps1`、`performance/run-variant.ps1`、`performance/game-test.ps1`。
- 自建 GPU 满载探针：`crates/capture/examples/gpu_load.rs`（仅测量用 example，不进入主程序）。
- 改动前设置备份：`performance/settings_backup_before_optimization.json`；最终已应用设置快照：`performance/settings/final_applied.json`。
