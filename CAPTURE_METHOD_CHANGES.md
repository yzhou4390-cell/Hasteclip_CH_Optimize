# 屏幕捕获方式：中文化与默认值调整

日期：2026-12-29

## 平台状态

- **Windows：done。** 说明已中文化，新默认改为 Desktop Duplication；`cargo check -p hasteclip` 成功，最终 release 构建成功，并在隔离实例实际打开、截图验证。
- **macOS / Linux：written only，未编译、未运行。** 该选项原本就只在 Windows 显示（`SCREEN_CAPTURE=cfg!(windows)`）；枚举默认/共享设置字段已改，本机没有其它平台工具链，不声称实机验证。

## 改了什么

### 1. 整段说明中文化

`crates/app/src/settings_ui.rs` 的 `SCREEN_CAPTURE_TIP` 由整段英文换成中文，技术术语保留 Desktop Duplication / Windows Graphics Capture 原名：

> 选择如何捕获整个屏幕。
>
> 自动：在 Windows 10 上优先使用 Desktop Duplication（不会出现黄色边框）；在 Windows 11 上使用 Windows Graphics Capture（系统会自行隐藏捕获边框）。
>
> Desktop Duplication：不显示黄色边框；但无法捕获连接在另一块显卡上的显示器（笔记本上很常见）。遇到这种情况请改用 Windows Graphics Capture。
>
> Windows Graphics Capture：兼容性更广；在 Windows 10 上捕获时屏幕周围会显示黄色边框。
>
> 此设置只用于捕获整个屏幕；游戏和应用始终使用 Windows Graphics Capture 捕获。

同时更新：

- 设置搜索关键词加入「屏幕捕获 / 捕获方式 / 桌面复制 / 黄色边框」，中文搜索也能找到该行。
- Desktop Duplication 的当前状态提示改为「HasteClip 默认方式：无黄色边框；无法捕获接在另一块显卡上的显示器」。
- 原来 Windows Graphics Capture 的「HasteClip 默认使用的经典捕获方式」改为「兼容性更广的现代捕获方式」，不再与新默认冲突。
- 之前遗留的英文测试断言同步改为中文预期。

### 2. 默认改为 Desktop Duplication

- `settings::ScreenCapture` 的 `#[default]` 从 `Auto` 移到 `Duplication`。
- `RecordSettings::default()` 的 `screen_capture` 从 `ScreenCapture::Auto` 改为 `ScreenCapture::Duplication`；因此全新安装/旧配置缺少该字段时默认显示并使用 Desktop Duplication。
- 下拉顺序改为 `Desktop Duplication` → `自动` → `Windows Graphics Capture`，默认项排第一；「自动」仍保留，供想按系统版本自动选择的用户主动使用。
- 不改写用户已经明确选择的设置值。真实用户设置磁盘值本来就是 `screen_capture=duplication`，保持。

## 验证

- `cargo check -p hasteclip`：exit 0，10.27s。
- Release build：exit 0，262.9s；产物 `target/release/hasteclip.exe` 72,551,424 字节；SHA-256 `88E29A1F76029786B9CF034841D161004A2ACB2397234C4D802A0225071575AF`。
- 用缺失 `screen_capture` 字段的隔离设置副本启动最终 release（实际用户的文件未动）：
  - 设置→视频→捕获方式：`屏幕捕获方式` 选中 **Desktop Duplication**，下方为中文默认说明。证据 [44-capture-default-duplication-light.png](design/implementation/raw/44-capture-default-duplication-light.png)。（[43-capture-default-video-settings-light.png](design/implementation/raw/43-capture-default-video-settings-light.png) 为设置页顶部对照。）
  - 点击该行 ⓘ 打开完整说明：整段为中文、无原英文残留，逐条保留 Windows 10/11 差异、无黄色边框说明、跨显卡/笔记本限制、游戏和应用固定 WGC 的边界。证据 [46-capture-explanation-chinese-release.png](design/implementation/raw/46-capture-explanation-chinese-release.png)。
- 隔离实例已停止；正常版已恢复运行：PID **15880**，`target/release/hasteclip.exe`，Responding。真实用户设置未覆盖：`screen_capture=duplication`、`theme=System`（显示 Light）、`fps=120`、`blend_fps=0`、`auto_start_buffer=true`、`output_dir=E:\录制\HasteClip`、`save_sound=glass-dawn`（enabled=false）。

> 备注：`cargo test -p hasteclip` 在本环境之前因下载开发依赖 `hound` 网络失败未能执行；本轮改过的测试断言已同步更新，并通过 `cargo check`，运行验证以最终 release 截图为准。
