# HasteClip · Quiet Glass UI 重构实施与测试记录

实施日期：2026-12-24　　对应已确认方向稿：[ design/UI_DESIGN_PROPOSAL.md ](design/UI_DESIGN_PROPOSAL.md)

> 后续反馈修复（全宽布局、调色数值直接输入、调色栏贴边修复、移除旧提示音/支持加载试听、删除定格功能）见 [QUIET_GLASS_ROUND2_REPORT.md](QUIET_GLASS_ROUND2_REPORT.md)。

## 平台状态

- **Windows：done。** `cargo check -p hasteclip` 成功；`cargo build --release --bin hasteclip` 成功（4m17s）；用隔离设置实例启动 release，在真实窗口逐屏点击复测，截图见 `design/implementation/raw/20…23`。Windows PDH GPU 采样在本机 RX 6800 XT 上读到真实编码引擎利用率。
- **macOS：written only，未编译、未运行。** 主题 token、圆角控件、三步向导、编辑器常驻导出侧栏是共享代码；`gpu_stats` 在非 Windows 上返回 `None`，性能卡只显示文字档位建议，不显示百分比。本机是 Windows，无法用 macOS 工具链构建。
- **Linux：written only，未编译、未运行。** 同 macOS，共享界面改动已写入，GPU 统计走无数字回退；本机无法验证 Linux 字体、窗管和原生标题栏。

> 当前工作区没有可用的 git 可执行文件，因此无法创建/切换分支；改动留在本机工作树，不能视为已经过三端构建、可合并到 main 的完成状态。

## 1. 用户确认的决策如何落地

| 确认项 | 实际实现 |
| --- | --- |
| 默认浅色；设置提供深色/浅色 | `Theme` 默认由 `System` 改为 `Light`；`Theme::ALL` 只剩 `[Light, Dark]`。旧设置里的 `System` 仍可反序列化，但 `preference()` 映射为 Light；设置→应用现在只有「浅色 / 深色」两个分段。实际用户设置未被改写。 |
| 深色和浅色都可用 | 两套 Quiet Glass `Pal`。浅色是蓝白底、白卡、蓝主按钮；深色是深蓝黑底、深蓝灰卡、同系统蓝主按钮。两套共用全部令牌/控件/主题切换，实测截图 09/10。 |
| 毛玻璃只在导航/浮层等，内容卡哑光 | 导航选中项改为蓝色半透明胶囊+蓝色发丝边；录入状态胶囊加描边与圆角；浮层/菜单/对话框 `pop` 改为较高透明度的颜色并加大圆角阴影；内容卡保持实色并加轻描边与柔和投影。**注：本批是 egui 内的材质色、透明度、边框和阴影近似，并未增加逐像素 backdrop blur 着色器。** |
| Windows 用原生右上窗口按钮 | 保留 winit 原生窗口装饰、右上最小化/最大化/关闭，不绘制原型左上的交通灯；保留并沿用 Windows caption tint，仅更新为 Quiet Glass 的浅/深色。 |
| 真实性能体检卡，取不到数据就不显示假数字 | `settings → 视频` 顶部新增性能体检卡。Windows 用 PDH `\GPU Engine(*)\Utilization Percentage` 的英文计数器名，过滤本进程 `pid_…_engtype_video…` 引擎求和；并显示采集真实 `CaptureHealth` 的编码帧数/跳过帧数。无采样时显示「档位建议 / 采样中」，不显示假百分比。 |
| 剪辑导出改用右侧常驻面板 | 移除编辑器的导出 popup；在 `editor.rs` 给左侧画面/走带/时间线预留宽度，右侧始终画导出规格面板。顶栏导出摘要变成普通按钮，点击会让面板边框高亮；内容仍全部来自原 `export_ui::rows`，所有输出选项都保留。 |
| 向导拆成三步 | 重写 `onboarding.rs` 为三步：①记录什么（目标、显示器、保存目录、保存热键）；②回放多长（自动开启、时长、内存/磁盘及容量估算、提示音、桌面音频、麦克风/设备）；③画质与性能（分辨率、帧率、编码性能、码率、编码器、调色）。上一步/继续/稍后设置/完成和重开向导都已实测。 |

## 2. 改动清单

| 文件 | 改动 |
| --- | --- |
| `crates/app/src/theme.rs` | 全新 `DARK`/`LIGHT` Quiet Glass token：蓝黑/蓝白底、抬升层次、蓝色主操作、语义色、半透明浮层。更新主题文档注释。 |
| `crates/app/src/ui_kit.rs` | `RADIUS 6→12`、`CARD_RADIUS 8→20`；窗口/菜单圆角增大；卡片加描边/柔和阴影/更大内边距；主按钮使用蓝色系统填充+高光细边；普通按钮加细边；分段控件滑块圆角加大；selection stroke 改蓝。 |
| `crates/app/src/shell.rs` | 导航选中项由中性白/灰块改为蓝色玻璃胶囊、蓝图标、细描边；录制状态容器圆角18+描边。 |
| `crates/app/src/settings.rs` | `Theme` 默认 Light，`ALL=[Light,Dark]`，旧 System 映射 Light；默认配置 theme Light。 |
| `crates/app/src/settings_ui.rs` | 外观选项改浅/深；新增 `performance_card`；保持已有锁定横幅/所有设置行。 |
| `crates/app/src/gpu_stats.rs`（新） | Windows PDH 可选的 HasteClip 进程视频引擎利用率采样器，1 秒一次；失败/非 Windows 返回 None。 |
| `crates/app/src/main.rs` | 注册 `gpu_stats`，`every_second` 更新一次；新增 `setup_step`。 |
| `crates/app/src/editor.rs` | 预留右栏区域、常驻导出 inspector、移除 popup 逻辑；保留原画面/走带/时间线/所有修改操作；输出改动仍进入撤销栈。 |
| `crates/app/src/export_ui.rs` | 标题改「导出规格」/18号字、说明更新，宽度自适应面板；其他字段/逻辑不动。 |
| `crates/app/src/onboarding.rs` | 三步向导重写，保留原始所有字段和配置写入；给回放缓存位置补充估算容量说明。 |
| `crates/app/Cargo.toml` | 增加 `Win32_System_Performance` feature 供 PDH 使用。 |

本批没有改 capture 采集/编码数据通路，也没有改真实 `%APPDATA%\hasteclip\settings.json`。

## 3. 自动化验证与截图证据

### 构建

- `cargo check -p hasteclip`：多次增量检查，最终 exit 0（6.8s）。
- Debug build：exit 0（首次49.2s，后续25s左右），用于逐屏快速回归。
- **Release build：exit 0，257.4s，`target/release/hasteclip.exe` 71,591,424 字节，SHA-256 `8FEAD6B07E0DD3AD7A7BF76F4F10E9CCDFC05E7DCBE0AB1780F71A26A808787B`。**
- `cargo test -p hasteclip --no-run`：exit 101，在下载开发依赖 `hound 3.5.1` 时网络失败；未进入我们的代码编译阶段，不是测试断言失败。本机已有 release 与运行时交互验证。

### 真实应用逐屏验证（截图均在 `design/implementation/raw/`）

| 证据 | 实机结果 |
| --- | --- |
| [01-light-first.png](design/implementation/raw/01-light-first.png) | 第一次在真实 Windows 窗口看到浅色 Quiet Glass：蓝白层级、蓝色主按钮、蓝色选中导航。 |
| [02-settings-first.png](design/implementation/raw/02-settings-first.png) | 设置默认浅色：圆角卡片、蓝色开关/选中态。 |
| [03-settings-video-performance-card.png](design/implementation/raw/03-settings-video-performance-card.png) | 空闲时性能体检卡只给档位建议和「档位预览…开启回放后显示真实编码负载」，无假百分比。 |
| [04-settings-video-live-before-gpu-fix.png](design/implementation/raw/04-settings-video-live-before-gpu-fix.png) | 第一次开回放后实时帧数已出现（编码60帧、未跳过），但 GPU 表仍「采样中」——记录为待修复缺陷。 |
| [05-player-quiet-glass-light.png](design/implementation/raw/05-player-quiet-glass-light.png) | 播放器浅色 chrome、蓝色播放与分享按钮、原有逐帧/音量/缩略图功能保留。 |
| [06-editor-first-light-bug.png](design/implementation/raw/06-editor-first-light-bug.png) | **缺陷记录**：第一版常驻导出栏从右边溢出，盖住预览右侧且被窗口裁切。 |
| [07-editor-sidebar-fixed-light.png](design/implementation/raw/07-editor-sidebar-fixed-light.png) | 修复后：左侧画面/走带/时间线缩窄到专属区域，右侧导出规格完整可见；保存/取消等仍可用。 |
| [09-settings-app-theme-light.png](design/implementation/raw/09-settings-app-theme-light.png) | 设置→应用：外观只有「浅色 / 深色」；当前浅色。 |
| [10-settings-app-theme-dark.png](design/implementation/raw/10-settings-app-theme-dark.png) | 点击深色后全应用即时切换：深蓝黑底、暗色原生标题栏、蓝色开关。 |
| [11-library-dark.png](design/implementation/raw/11-library-dark.png) | 深色片段库：柔和蓝黑层次、圆角选中胶囊、白色正文可读。 |
| [12-library-dark-replaying.png](design/implementation/raw/12-library-dark-replaying.png) | 深色下开始即时回放：绿色状态点/文字、蓝色保存按钮、真实快捷键。 |
| [13-settings-video-dark-live-gpu.png](design/implementation/raw/13-settings-video-dark-live-gpu.png) | **GPU 修复后**：深色回放运行中仪表显示真实 **28% GPU 编码负载**、实时「编码61帧，未跳过帧」；锁定横幅正常。 |
| [14-onboarding-step1-dark.png](design/implementation/raw/14-onboarding-step1-dark.png) / [15-onboarding-step2-dark.png](design/implementation/raw/15-onboarding-step2-dark.png) / [16-onboarding-step3-dark.png](design/implementation/raw/16-onboarding-step3-dark.png) | 三步向导：1/3 目标/目录/热键；2/3 自动开启/时长/缓存容量/音频；3/3 分辨率/帧率/编码性能/码率/编码器/调色。按钮实际前进/后退/完成。 |
| [17-sources-dark.png](design/implementation/raw/17-sources-dark.png) | 采集源在深色下仍可读：场景、预览、画面图层、音频电平/推子正常。 |
| [18-settings-library-dark.png](design/implementation/raw/18-settings-library-dark.png) / [19-import-dialog-dark.png](design/implementation/raw/19-import-dialog-dark.png) | 二级设置页/导入对话框自动继承 Quiet Glass：深色、蓝开关、20px圆角、浮层阴影；原功能仍可操作。 |
| [20-release-default-light.png](design/implementation/raw/20-release-default-light.png) | **最终 release** 用不带主题覆盖的隔离设置启动：实际显示浅色+新向导第1步；没有使用原型里的交通灯，保留原生右上按钮。 |
| [21-release-onboarding-step2-light.png](design/implementation/raw/21-release-onboarding-step2-light.png) | release 浅色向导第2步，半透明浮层/圆角/蓝色主按钮；随后实际继续到第3步并完成，出现「初始配置已保存」toast。 |
| [22-release-settings-video-live-gpu-light.png](design/implementation/raw/22-release-settings-video-live-gpu-light.png) | **最终 release 实机**：回放中浅色视频页读出真实 **27% GPU 编码负载**与实时编码60帧/未跳过帧。 |
| [23-restored-normal-light.png](design/implementation/raw/23-restored-normal-light.png) | 停止隔离实例后以真实设置重启正常版：浅色（旧 System 映射 Light）、运行中、真实片段库、原生右上按钮。 |

## 4. 发现问题 → 修复 → 复测记录

1. **首次 `cargo check` 报错（已修）**：`Color32::from_rgb` 少传两个参数；`match` 的 `rect_stroke` 返回 ShapeIdx 与 `()` 分支不一致。改为 `(r,g,b)` 三个参数并给分支加块/分号；再次 check exit 0。
2. **编辑器右侧常驻栏溢出（已修）**：第一版只调用 `ui.set_max_width(left_w)`，实际图片/时间线仍按整窗绘制，面板压上去并被窗口右边裁切（截图06）。改为 `outer_ui.new_child(UiBuilder::new().max_rect(left_rect))` 真正分配左侧区域；重新 build/debug 实测截图07：预览、走带、时间线都在左区，右栏标题/裁剪/编码/分辨率/帧率/目标/质量/估算完整可见，无横向越界。
3. **GPU 性能仪表一直「采样中」（已修）**：真实 Windows GPU Engine 实例名是小写的 `…engtype_video codec 1`，最初过滤 `engtype_VideoEncode` 永远匹配不到。先以 `Get-Counter '\GPU Engine(*)\Utilization Percentage'` 查到真实实例，再改过滤为不区分大小写匹配 `engtype_video` 并排除 3D/copy；最终 release 分别实测到 27% 和28% 的真实负载，与前期性能报告约28%吻合。
4. **测试中一次坐标点击未生效（非产品缺陷）**：调试实例从编辑器返回时有一次点击窗口暂未接收，重读截图后单独重试成功；没有把这次当成功能通过。后续向导每一步都用新截图重新定位。
5. **未发现最终 release 的阻断性崩溃/卡死**：release 正常启动、导入向导、完成配置、开始回放、读取 GPU 统计、切换浅/深色、打开播放器/编辑器路径均响应。

## 5. 已知边界 / 下一步建议

- **毛玻璃为 egui 近似实现**：本批完成色彩、透明度、圆角、描边、阴影和层级；没有用 GPU 对背景做真实模糊采样。若你要求与网页原型一样的逐像素模糊，需要下一批专门做离屏模糊/采样或平台材质集成，并重新做性能测试。
- **不是逐屏像素复刻网页原型**：片段库仍是现有信息架构和密度，只统一 Quiet Glass 主题与圆角；播放器沿用原走带/缩略图布局，只更新主题和蓝色交互；采集源/设置其余页主要继承全局 token。已落地的是你明确接受的结构改动：默认浅色+深浅切换、原生按钮、性能卡、常驻导出侧栏、三步向导、二级浮层统一。
- 旧问题仍在：回放运行中窄窗页头会压缩「片段/截图/最新优先」文字（未引入新回归）；部分动态默认名称与导入归类仍可能英文混合；截图查看器/合集等没有单独重绘布局，但继承新主题。
- 编辑器中右侧栏占 286–318px，1042×732 已实测无溢出，但在 <930px 的窗口会进一步挤压时间线，建议下一轮测 800px 左右并加折叠 inspector 的行为。
- macOS/Linux 共享代码未构建、未运行；GPU 采样只在 Windows 实现，其它平台性能卡是无数字建议（符合「拿不到数据不显示假数字」）。

## 6. 当前机器状态

- 已停止隔离 debug/release 测试实例。
- 正常版已恢复运行：PID **22928**，路径 `D:\Programming\Project\Rust\Hasteclip\target\release\hasteclip.exe`，窗口标题 HasteClip，响应正常。
- 真实用户设置未被测试修改：`theme=System`（按新规则显示 Light）、`fps=60`、`blend_fps=120`、`auto_start_buffer=true`、`output_dir=E:\录制\HasteClip`、`setup_shown=1`。隔离 release 设置副本仅写到 `usability-audit/release-settings.json`。
- 当前正常版正在使用真实设置运行并显示浅色 Quiet Glass，见截图23。
