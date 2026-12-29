# HasteClip 加入 HEVC（H.265）支持报告

日期：2026-12-29

## 平台状态

```
Windows: done；cargo check、app/capture/media 全量单测通过；实机完成 HEVC 硬件与软件录制、MP4 探测、播放、剪辑、导出，并已安装最终 release
macOS: written；VideoToolbox 录制与解码、ffmpeg 导出路径已写入；本机没有 macOS 工具链，未编译、未运行
Linux: written；ffmpeg 的 HEVC 录制/解码与 mp4mux 路径已写入；本机没有 Linux 工具链，未编译、未运行
```

## 1. 现在支持到哪里

### 录制

- 设置里的“视频编码”现在有 H.264、HEVC、AV1 三个选项；AV1 的路线没有改动。
- **Windows**：HEVC 通过 Media Foundation 编码。
  - 显卡提供 HEVC MFT 时使用硬件编码器（这台 RX 6800 XT 上是 `AMDh265Encoder`）。
  - 显卡不支持时，自动模式可落到系统的软件 HEVC 编码器 `HEVCVideoExtensionEncoder`。
  - 编码器选择“硬件”或“自动”但没有可用 HEVC 编码器时，界面和日志会说明原因，并回退到 H.264，不会录出一个空文件。
  - 直播推流仍然固定 H.264。
- **macOS**：新增了 VideoToolbox HEVC 会话（`kCMVideoCodecType_HEVC`、Main AutoLevel）以及硬件/软件能力探测；录制仍由 AVAssetWriter 写入 MP4/MOV。
- **Linux**：走 ffmpeg 的 `hevc_nvenc`、`hevc_vaapi` 或 `libx265`，按编码器、硬件和软件模式选择；没有 HEVC 编码器时回退 H.264。
- HEVC 使用 Main、8-bit、4:2:0，关闭 B 帧，关键帧间隔和低延迟设置沿用原有录制策略。

### 封装、索引与播放

- 自研 MP4/MOV writer 新增 `hvcC` 和 `hvc1` 样本条目，HEVC 帧转换为 4 字节长度前缀，VPS/SPS/PPS 放进 `hvcC`。
- MP4 索引能解析 `hvc1` / `hev1` 与 `hvcC`，读出参数集和 NAL 长度。
- Windows 直接解码路径新增 HEVC：`MFVideoFormat_HEVC`，关键帧前自动补 VPS/SPS/PPS，硬件 HEVC 解码器可用时直接走 GPU。
- macOS 播放路径为 HEVC 生成带 `hvcC` 的 `CMFormatDescription`；Linux 的 libavcodec 路径增加 HEVC codec id。
- 代理/缩略图链路会把“本机没有 HEVC 解码器”的片段按原有方式交给 ffmpeg 代理。
- MOV 的 `ftyp` 保持 `qt  ` 品牌；MP4 有 `hvc1` 兼容品牌。

### 导出、剪辑与分享

- 媒体层能探测 HEVC，`原始编码` 会保留 HEVC；导出菜单新增 HEVC。
- 导出到 HEVC 时选择可用编码器：NVENC / AMF / Quick Sync / VA-API / VideoToolbox，再回退到 `libx265`；使用 Main profile 和 `hvc1` 标签。
- 导出到 H.264 或 HEVC 都可用；视频码率按 0.12（H.264）、0.09（HEVC）、0.075（AV1）的 Balanced 比例换算。
- 剪辑器、快速压缩（释放空间）和“保存副本”都同步支持 HEVC；纯 H.264/HEVC 片段在规格不变时可以按原码流智能复制片段。
- **分享链接与云端网页播放仍强制 H.264/AAC**，HEVC 片段上传前会转成 H.264，不会把浏览器不能播放的 HEVC 当作网页可播放编码。

### 设置与文案

- 设置里的 HEVC 选项只在探测到可用 HEVC 编码器时出现；已经写在配置里、但当前机器编码器不可用时，会显示当前选项并明确提示回退到 H.264。
- 码率档位按 HEVC 的 0.09 bits/pixel/frame 重新计算；1080p60 的均衡档位约为 11 Mbps。
- 界面与提示为中文；HEVC 的搜索词包含 `hevc`、`h.265`、`h265`。
- README 的编码说明已更新。AV1 的编码、导出与封装路线保持不变；由于新的视频编码分段控件只能整体启用或禁用，本机没有 AV1 编码器时 AV1 选项现在会隐藏，不再显示为一个禁用的分段（有 AV1 编码器时仍会出现，已写入配置时也会保留并解释回退原因）。

## 2. Windows 实机验证

### 硬件与软件编码

隔离测试中确认：

```text
HevcSupport { hardware: true, software: true }
hardware: AMDh265Encoder
software: HEVCVideoExtensionEncoder
```

- 硬件测试：1280×720、60 fps、60 帧，输出由 ffprobe 确认为 `codec_name=hevc`，HasteClip 的索引和直接解码器都能完整读出 60 帧。
- 软件测试：640×360、30 fps、30 帧，ffprobe 确认 `hevc`，索引可读。
- 真实软件时，测试输出文件由既有 writer 写入并完成关闭。

### 应用内录制

用隔离配置（不写真实设置）启动最终调试实例，在 1920×1080 / 60 fps / HEVC 硬件模式下让回放缓冲保存片段：

```text
codec_name=hevc
profile=Main
codec_tag_string=hvc1
width=1920
height=1080
pix_fmt=yuv420p
avg_frame_rate=60/1
nb_frames=280
```

录制日志中的编码器为硬件 HEVC，保存文件约 8.3 MB，目标码率 20 Mbps 时实际平均约 9.6 Mbps（桌面静态画面下 VBR 没有用满目标）。录出的 HEVC 片段在 HasteClip 查看器中能显示画面与缩略图，在剪辑器中能打开。

### 导出

同一段真实 HEVC 片段通过媒体层测试实际导出，并分别验证了显卡路径和 ffmpeg 路径：

```text
export: encoding with AMDh265Encoder  -> codec Hevc, 1280x720, 30 fps
export: encoding with AMDh264Encoder  -> codec H264, 1280x720, 30 fps
ffmpeg 路径同样得到 Hevc 与 H264 两个输出
```

- 导出目标为 HEVC 时，编码为 HEVC；目标为 H.264 时，编码为 H.264。
- `HASTECLIP_EXPORT_FFMPEG=1` 的纯 ffmpeg 路径也已验证，HEVC 输出使用可用的 `hevc_amf` 或 `libx265`。

### 界面

在隔离设置下实际看过：

- 设置 → 视频 → 视频编码中 H.264 / HEVC 分段，HEVC 选中时显示“同等画质下文件体积比 H.264 小约 25%，兼容性不如 H.264”。
- 剪辑器右侧导出规格显示 `原始编码 (HEVC)`，编码格式下拉中有 `HEVC`，说明为“比 H.264 更省空间”。

## 3. 测试与构建

- `cargo check -p hasteclip`：通过。
- `cargo test -p hasteclip`：**421 passed, 0 failed, 29 ignored**。
- `cargo test -p capture`：**187 passed, 0 failed, 28 ignored**。
- `cargo test -p media`：**25 passed, 0 failed, 4 ignored**。
- `cargo test -p capture hevc_ -- --ignored --nocapture`：硬件、软件 HEVC 编码测试通过。
- `cargo test -p media hevc_source_exports -- --ignored --nocapture`：显卡导出与 `HASTECLIP_EXPORT_FFMPEG=1` 导出均通过。
- 顺带修正了 `a_tenth_of_a_second_waits` 的过期期望值：代码早就使用 Balanced `(fps/6).clamp(12,36)` 的队列，但测试仍断言旧的 `[8,8,12,24,24]`；现在与实现一致。
- `cargo clippy -p hasteclip`：仍有仓库原有的 6 个 `disallowed_methods` 错误（`account_ui.rs` / `cloud_ui.rs` / `settings_ui.rs` 中的 `TextEdit::singleline`，以及 `sources_ui.rs` 中的 `Slider`），另有既存 warning；本次 HEVC 的设置选项使用现有 `Seg` 分段控件，没有新增违规控件。

## 4. 最终 release

- 安装后的常规实例：`PID 16904`。
- 可执行文件：`target/release/hasteclip.exe`，`72,654,848` 字节。
- SHA-256：`59C0244F622A758D8F12F7E05117EEE49C388129A416A2BAA2A3E25A93D55B1F`。
- 真实设置保持用户原来的 **2560×1440 / 280 fps / H.264 硬件 / 250 Mbps**；`library_limit_gb` 仍为 **200**，未改动。
- 隔离测试用的 HEVC 库、测试配置和临时探针已清理。

## 5. 已知边界

- **HEVC 不会让 1440p 280fps 更快**。RX 6800 XT 的 HEVC 与 H.264 共用同一块 VCN 编码器，HEVC 编码工具更复杂，固定分辨率下实时吞吐通常持平或更低。本次没有把 280fps 当作可达成目标；实际验证的是 60fps 录制，以及编码/封装/播放/导出的正确性。
- Windows 需要系统能枚举到 HEVC 编码器（显卡驱动或已安装的 HEVC 视频扩展）。没有时设置会隐藏或回退 H.264。
- macOS / Linux 的代码虽已写入，但本机没有对应工具链，**没有编译和实机验证**；macOS 的 HEVC 录制依赖 VideoToolbox，Linux 的 HEVC 录制依赖 ffmpeg 的 `libx265` / VA-API / NVENC 支持。它们在对应平台上的问题需要在那些平台上继续确认。
- AV1 仍是原有状态；当前 RX 6800 XT 的 AV1 硬件解码不会被这次改动改变。
