# 片段库总容量循环清理与 AV1 / H.264 说明

日期：2026-12-29

## 平台状态

```
Windows: done; cargo check、目标单测、debug/release 构建和隔离库实际删盘验证通过，最终 release 已运行
macOS: written; 共享 Rust 代码已实现，但本机未编译、未运行
Linux: written; 共享 Rust 代码已实现，但本机未编译、未运行
```

清理逻辑、设置字段、界面和占用保护都在共享代码中，没有新增平台专属分支；但本机只有 Windows 工具链，macOS 与 Linux 的编译和实机行为没有在这里验证。

## 1. 片段库总容量上限（自动循环清理）

### 你会在哪里看到

设置 → **片段库** → **总容量上限**。默认关闭。打开开关后默认 **50 GB**，可直接输入 `1–100000 GB`，也可从 20 / 50 / 100 / 200 / 500 / 1000 GB 中选。没有单独的“开始”按钮：开启后自动生效，每秒检查一次，也在首次启动和保存新片段后自动执行。

### 规则

- **统计范围**：本机视频片段文件 + 剪辑时保留的原片/编辑素材（`.hasteclip` 里对应的占用）。不含截图，也不含只有云端、本机没有文件的卡片。
- **超限处理**：从最旧视频片段开始，**永久删除**（含它的剪辑素材），直到回到上限以内。删除时才能释放容量，所以不经过回收站，也没有 Undo；设置页的说明和悬停提示会明确提示这一点。
- **始终保留最新视频片段**：如果最新片段本身就超过上限，它会保留，设置页会显示超出并说明暂时不能继续清理；不会为了凑上限把刚保存的唯一新片段也删掉。
- **使用中的片段先跳过**：正在播放、编辑、渲染、被分享任务读取、上传/下载或等待移除本机副本的片段不会被删，下一轮自动重试。
- **云端**：如果云端已经确认保存了该片段的当前版本，清理只永久移除本机文件，卡片和云端副本保留；否则按普通永久删除处理。
- **不会**把上限同步到其他电脑：不同电脑的硬盘余量和片段库不同，这个会删文件的策略保持本机设置。
- 切换“片段保存目录”后，对新的目录同样生效。

### 实现位置

| 文件 | 改动 |
| --- | --- |
| `crates/app/src/retention.rs` | 新增：容量统计、最旧优先的清理计划、保护路径判断、永久删除与云端保留、单测 |
| `crates/app/src/main.rs` | `App` 记录清理提示状态；每秒逻辑在扫描片段库后执行一次清理 |
| `crates/app/src/settings.rs` | 新增本机持久化设置 `library_limit_gb: Option<u32>` |
| `crates/app/src/settings_ui.rs` | 设置页“片段库”新增总容量上限开关和 GB 数值框；搜索关键词、容量提示和搜索测试 |
| `crates/app/src/links.rs` | 分享任务暴露其正在读取的片段路径，清理时跳过 |
| `crates/app/src/cloud_ui.rs` | 云端上传/下载/已确认本机移除任务暴露活跃路径，清理时跳过 |

### 验证

目标单测与设置测试共 7 项通过：

```text
retention::tests::gibibytes_convert_without_overflow ... ok
retention::tests::only_local_videos_and_their_kept_assets_count ... ok
retention::tests::screenshots_and_cloud_only_cards_never_trigger_or_join_cleanup ... ok
retention::tests::oldest_clips_go_first_until_under_the_limit ... ok
retention::tests::newest_and_in_use_clips_are_left_alone ... ok
settings::library_limit_tests::local_library_limit_round_trips_and_defaults_off ... ok
settings_ui::search_tests::panes_hold_every_group_once ... ok
```

隔离实际片段库验证（**没有改你的真实设置**）：

1. 放入 43 个真实视频副本，共 1.066 GiB，另放一个 20 MiB、时间更早的截图；上限设为 1 GB（与应用容量显示一致的 1024 进制）。
2. 自动清理删除最旧的 3 个视频（文件名从 10:00:00 到 10:02:00），剩余 40 个视频、1,064,884,200 字节（约 1016 MiB），低于 1 GiB；最新视频和截图都保留。
3. 应用继续运行时再放入 10:43:00、10:44:00 两个新视频；下一轮自动清理又删除最旧的两个（10:03:00、10:04:00），数量回到 40，最新的两个新视频保留。
4. 用最终 release 二进制在新建的隔离库重复第 1–2 步，同样删 3 留 40，截图保留。

界面截图（隔离 debug 实例，用于核对 UI；最终 release 另行通过实际清理验证）：

- [清理前：开关关闭，显示当前占用](<design/implementation/raw/61-retention-limit-off-current-usage.png>)
- [开启：默认 50 GB，未到上限不删除](<design/implementation/raw/62-retention-limit-enabled-50gb.png>)
- [1 GB 上限自动清理后：1016 MB / 1.0 GB](<design/implementation/raw/63-retention-auto-cleanup-1gb.png>)

### 边界与已知事项

- 大小只统计“视频片段 + 与片段绑定的剪辑素材”，不是整个目录里任意文件的递归占用；截图和仅云端卡片不计入这一轮自动清理。
- 最新片段始终保留，因此极端情况下库可以最多超出上限一个最新片段的大小；界面会显示原因并在有片段释放后重试。
- 按项目要求运行了 `cargo clippy -p hasteclip`。整条命令仍以既有错误结束：`account_ui.rs` 3 处、`cloud_ui.rs` 1 处、`settings_ui.rs` 更新地址 1 处 `egui::TextEdit::singleline`，以及 `sources_ui.rs` 的 `egui::Slider`；这些都不是本次新增的行。编译日志和告警列表里没有本次新增/修改的清理代码项。未顺手改这些既有输入组件，避免扩大本次改动范围。
- 真实设置仍是 `library_limit_gb = null`（关闭），所以你的 HasteClip 还不会自动删文件；需要你到“片段库”打开并设置上限。当前常规实例 `PID 16964` 运行的是最终 release。

## 2. RX 6800 XT 能否用 AV1

**硬件 AV1 编码：不能。** RX 6800 XT 是 RDNA 2，规格只有 AV1 解码，没有 AV1 硬件编码；RDNA 3（RX 7000 系）才加入 AV1 编码。驱动、FFmpeg/AMF 或任何开源项目都不能补出不存在的硬件编码单元。AMD 的 AMF SDK 即使开源，AV1 硬件编码也只会在支持 RDNA 3 及以上的显卡上打开。参考：

- [LTT Labs：RX 6800 XT 规格（AV1 Encode: No）](https://www.lttlabs.com/products/graphics-cards/amd-radeon-rx-6800-xt)
- [AMD Radeon RX 6800 XT 驱动/规格页](https://www.amd.com/en/support/downloads/drivers.html/graphics/radeon-rx/radeon-rx-6000-series/amd-radeon-rx-6800-xt.html)
- [AMD AMF SDK（AV1 硬件编码依赖受支持 GPU）](https://github.com/GPUOpen-LibrariesAndSDKs/AMF)

### 后续复测：你的显卡确实支持 AV1 解码

用你提供的 `Test-AV1Decode.ps1 -ShowProfiles` 在最终环境复测：

```text
AMD Radeon RX 6800 XT  AMD  0x73BF  AV1HardwareDecode=True  OK  16337 MiB  DecoderProfileCount=24
... profiles include b8be4ccb-cf53-46ba-8d59-d6b8a6da5d2a (AV1 Main decoder)
RESULT: At least one hardware adapter reports the AV1 Main decoder profile.
```

脚本读的是 `ID3D11VideoDevice` 的 **DXVA 解码 profile**，证明 RX 6800 XT 的 AV1 硬件解码可用；它不是编码测试。又用本机 FFmpeg AMF 实测硬件编码：

```text
-c:v av1_amf   -> CreateComponent(AMFVideoEncoderHW_AV1) failed (exit -1129203192)
-c:v h264_amf  -> exit 0（AMF 本身正常）
```

所以更准确的说法是：**RX 6800 XT 支持 AV1 硬件解码，适合播放 AV1；不支持 AV1 硬件编码，录制/导出 AV1 不能靠它完成。** 之前如果表述成“显卡不支持 AV1”过于笼统，这里以“解码已支持、编码不支持”为准。

**HasteClip 当前在这台电脑上的 AV1：**

- HasteClip 的 Windows 录制支持两种 AV1：显卡的硬件 AV1，或 CPU 上用 SVT-AV1（`libsvtav1`）。
- 本机实测自带的 `ffmpeg.exe` 是 **9.0.2 essentials build**，编码器列表里有 `libaom-av1`、`av1_amf`、`av1_nvenc` 等，但**没有 `libsvtav1`**；RX 6800 XT 又没有硬件 AV1。因此当前 HasteClip 判定为不支持 AV1 录制，选择自动会回退 H.264，软件 AV1 也不可用。
- 要让 HasteClip 用 CPU 编 AV1，可以把一个**带 `libsvtav1` 的完整 FFmpeg** 放到 `hasteclip.exe` 同目录的 `ffmpeg.exe`（开发/便携版在 `target/release/ffmpeg.exe`，已安装版在 `%LOCALAPPDATA%\HasteClip\current\ffmpeg.exe`，替换前备份原文件），重启 HasteClip。Gyan 的 build 页面明确把 `libsvtav1` 列在 full build 的额外库里：[Gyan FFmpeg builds](https://www.gyan.dev/ffmpeg/builds/)、[GyanD/codexffmpeg](https://github.com/GyanD/codexffmpeg)。安装版更新时可能覆盖手工替换的文件，这是临时方案。
- **不要为了 2K 280fps 去走 CPU AV1**：SVT-AV1 在 7800X3D 上做离线压缩可以，实时 1440p280 编码不现实；即使 H.264 120fps 也不是随便就能稳。AV1 的正确用法是“H.264 录制后，离线转 AV1 存档”，而不是用 CPU 硬顶实时高帧率。

### GitHub 开源项目（都是 CPU 软件 AV1，不会让 RX 6800 XT 长出硬件编码器）

- [AOMediaCodec/SVT-AV1](https://github.com/AOMediaCodec/SVT-AV1)：目前最实用的高吞吐 AV1 软件编码器，HasteClip 的软件录制路径用的就是它。GitHub 是当前规范仓库。
- [xiph/rav1e](https://github.com/xiph/rav1e)：Rust 写的 AV1 编码器，适合集成，但高分辨率高帧率实时也吃力。
- [rust-av/Av1an](https://github.com/rust-av/Av1an)：把视频按场景分块、并行调用 SVT-AV1/rav1e/libaom 等做离线批量转码的框架。
- [AMD GPUOpen AMF](https://github.com/GPUOpen-LibrariesAndSDKs/AMF)：AMD 硬件编解码访问层，是开源的；它的 AV1 编码同样需要 RDNA 3+ 硬件。
- [FFmpeg](https://github.com/FFmpeg/FFmpeg)：把这些编码器接进转码流程的工具；自带 build 加进 SVT-AV1 才方便用 `libsvtav1`。
- [libaom](https://aomedia.googlesource.com/aom/)：AV1 参考软件编码器，画质基准，实时速度最差；本机 ffmpeg 的 `libaom-av1` 就在这个分支里。

实用路线：

1. **最省事**：继续用 H.264 录制，想要更小文件就把已经录好的片段离线转 AV1；直播推流保持 H.264。
2. **要在 HasteClip 内录制 AV1**：换带 `libsvtav1` 的 FFmpeg，然后在 HasteClip 选 AV1 + 自动/软件编码；先明确接受 CPU 负载和较低帧率、分辨率。
3. **要 1440p 高帧率硬件 AV1**：换 RX 7000 系或更新的 AMD 显卡，或 RTX 40 系/Intel Arc，并让 HasteClip 能识别硬件 AV1。

## 3. 必须用 H.264 的话，能优化什么

优先级是**降低编码负载 > 更换硬件**；在现有 RX 6800 XT 上改 HasteClip 的 CPU/软件代码，不能把 VCN 的 1440p 吞吐变出来。

- 日志已是 H.264 硬件编码 + `HighPerformance`，编码提交队列每 5 秒窗口约 1399 次尝试丢弃约 770–817 次（`queue full`），无空闲帧 0、追赶丢失 0；GPU 完成中位数约 4–7 ms，高于 280fps 的 3.57 ms 单帧预算。这是硬件编码吞吐饱和，不是 Python/C++/Rust 层的小优化能解决的。
- 软件 H.264（x264 / OpenH264）在 7800X3D 上跑 1440p280 更慢；把编码器从硬件改成软件只会更差。
- 能操作的是：1440p120 或 1440p60（最稳）；要更高帧率可试 1080p 并接受并非每个输出帧都有新画面；把码率从 250 Mbps 降到均衡/合理档位能减轻负担，但不能弥补 129fps 到 280fps 的吞吐差。此前同一张卡实测 1440p120 的 VCN 已约 55%，280 的像素吞吐约是它的 2.33 倍。
- 真要 2K 280fps 的 H.264：需要更强的硬件编码器（更强的新显卡/另一台录制 PC），并确认游戏本身在不录制时能稳定输出超过 280fps；当前实测文件只拿到约 129 帧/秒的平均值，且源只有约 190 张新画面/秒。

## 4. 补充：H.265 / HEVC 硬件编码

> 后续更新：HEVC 编码、MP4 封装、播放与导出已经实现，详见 `HEVC_REPORT.md`；本节保留的是实现前的硬件调查记录。

- **RX 6800 XT 的硬件支持**：支持 HEVC 硬件编码。用本机自带 FFmpeg 的 `hevc_amf` 在 320×240 上实测编码成功，退出码 0；`h264_amf` 也成功，`av1_amf` 失败。Windows 的 `Microsoft.HEVCVideoExtension` 2.4.45.0 也已安装，HEVC 解码播放没有问题。
- **HasteClip 当前支持**：还没有。`capture::VideoCodec`、`settings::VideoCodec`、录制编码器、导出编码器、MP4 封装和设置界面都只有 H.264 / AV1（另加内部 Other 解码分类），没有 `hevc` 分支；所以设置里当然也选不到“H.265/HEVC 硬件编码”。这不是打开隐藏开关，而是需要新增一套编码/封装/导出路径（还要按项目规则覆盖 macOS VideoToolbox、Linux VAAPI/NVENC 等平台）。
- **压缩效率 / 画质**：HEVC 比 H.264 省码率，通常相同主观画质可少约 20–50% 体积（具体看画面复杂度、编码器实现和码率），适合想减小文件体积的离线存档。
- **编码速度**：不会更快。两者都走同一块 VCN，HEVC 的编码工具更复杂；固定 1440p 分辨率下，硬件编码的实时帧率上限通常不会高于 H.264，很多实现还更低。当前 280fps 的瓶颈已经是 VCN 队列满，换 HEVC 不可能把平均 129fps 拉到 280fps，最可能的结果是同样甚至更早饱和。
- **兼容性**：HEVC 不如 H.264 通用（浏览器、旧软件、部分平台/设备会碰到授权或解码扩展问题）；你这台 Windows 的扩展已装，但分享给别人的设备未必都能直接播放。直播推流仍建议 H.264。

结论：HEVC 对“同画质减小文件”有价值，对“让 2K 280fps 跑起来”没有价值；如果要在 HasteClip 里用，需要先实现 HEVC 录制/导出支持，再按 120fps 左右的现实码率使用。

## 最终产物

- 最终 release：`target/release/hasteclip.exe`，72,628,224 字节，SHA-256 `836B4DD511E1018B121E70299CF3BBA0FB893AEF0F0604C99E207807B5A30E2F`。
- 写这份报告时正常实例为 `PID 16964`；随后又完成一次中文化与导出相关更新，当前实例为 `PID 10008`。本报告完成时真实设置里的总容量上限为关闭；最终交付前再次检查时已是 **200 GB**（隔离测试使用独立配置文件，没有写入真实设置，应是你在界面中开启的），录制设置仍是你原来的 2560×1440 / 280fps / H.264 硬件 / 250 Mbps。
- 本次只修改 HasteClip 代码和构建产物；没有替换你的 FFmpeg，也没有替你安装 AV1 编码器。
