# 码率档位联动与更新状态修正报告

日期：2026-12-29

## 平台状态

- **Windows：done。** `cargo check -p hasteclip` 成功；最终 release 构建成功（256.6s）；隔离 release 实测高画质预设随画质参数重算、Custom 保留、About 已是最新版本及网络/HTTP 错误状态；正常版已恢复运行。
- **macOS / Linux：written only，未编译、未运行。** `QualityPreset`/`video_quality_preset`、`reconcile_video_quality` 为共享代码；更新默认 URL/迁移为共享设置，但更新检查实机仅 Windows。本机无其它平台工具链。

## 1. 画质 / 码率：从“一次性数字”改为“持久化档位 + 响应式码率”

### 根因

旧实现只保存 `video_bitrate_mbps` 数值，界面每次由当前分辨率/帧率推荐值反推它属于哪一档。
例如高画质在 1080p120 H.264 下是 60 Mbps；把分辨率改成 1440p120 后推荐值变成55（高画质应为110），旧数字60不再匹配任何预设：三个按钮都没有选中、说明文字变成自定义码率。用户必须再点一次。旧设置也没有“用户选的是哪一档”的独立记录。

### 新模型

`crates/app/src/settings.rs`：

- 新增 `QualityPreset { Smaller, Balanced, High, Custom }`（默认 Balanced）。
- `RecordSettings` 新增持久化字段 `video_quality_preset: Option<QualityPreset>`，序列化名 `video_quality_preset`，写进正常 settings JSON。
- `SyncableSettings` / `to_syncable` / `apply_syncable` 也带上该字段，跨电脑同步不再只带一个会过期的 Mbps。
- 新默认是 `Some(Balanced)`，默认数值只是占位，首帧按实际画面重新计算。
- 旧设置缺字段时为 `None`：首次协调只在旧数值**恰好等于**当前某个预设时恢复该档；否则按原数值保留为 `Custom`，不猜测、不偷偷改用户手输值。

`crates/app/src/settings_ui.rs`：

- `App::ui` 每帧绘制前调用 `reconcile_video_quality()`；内置档位（较小/均衡/高画质）每次都按**当前分辨率/画幅、帧率、视频编码的推荐值**重算 `video_bitrate_mbps`；`Custom` 永不被自动覆盖。
- `recommended_mbps` / `presets_for` 仍沿用既有码率算法，例如 H.264 1440p120 推荐 Balanced55、High110；分辨率、帧率、AV1/H.264 切换、宽高比、裁剪、显示源尺寸变化都会在下一帧流入重算。
- 切换视频编码的旧 `carry_over_preset_mbps` 移除，改为 `reconcile_video_quality()`：按持久化档位重算新编码码率；Custom 保持手输数字。
- `quality_field` 直接读取/写入 `video_quality_preset`：点较小/均衡/高画质同时写入该档和当前 Mbps；手输数字只有恰好等于某一档才恢复该档，否则记 `Custom`。
- 搜索/设置行的说明更新为“会记住这一档，并在修改分辨率、帧率或编码时自动重算码率；直接输入数值才是自定义”。
- 首启向导的 `quality_field` 同步使用持久化档位。

### 实机验证（截图在 `design/implementation/raw/`）

使用有效隔离 JSON（真实用户文件不参与测试），其中故意把 `video_bitrate_mbps` 写成过期值，验证启动协调后立即以当前画面重算，并显示正确选中档：

| 配置（都存 `video_quality_preset = high`） | 旧过期 Mbps | 启动后实际显示 | 证据 |
| --- | ---: | --- | --- |
| H.264 2560×1440，60 fps | 30 | **高画质选中，50 Mbps**，每分钟约365 MB | [53-quality-high-1440p60-derived50.png](design/implementation/raw/53-quality-high-1440p60-derived50.png) |
| H.264 2560×1440，120 fps | 50 | **高画质选中，110 Mbps**，每分钟约799 MB | [54-quality-high-1440p120-derived110.png](design/implementation/raw/54-quality-high-1440p120-derived110.png)、最终 release [57-release-quality-high-1440p120-110mbps.png](design/implementation/raw/57-release-quality-high-1440p120-110mbps.png) |
| H.264 1920×1080，60 fps | 110 | **高画质选中，30 Mbps**，每分钟约221 MB | [55-quality-high-1080p60-derived30.png](design/implementation/raw/55-quality-high-1080p60-derived30.png) |
| `video_quality_preset = custom`，H.264 1440p60 | 77 | 77 Mbps 保留，无内置档按钮被强制点亮，说明显示自定义码率 | [56-quality-custom-77-preserved.png](design/implementation/raw/56-quality-custom-77-preserved.png) |

**持久化实证**：正常版启动后，真实 settings JSON 自动新增/写回
`"video_quality_preset": "custom"`（原因见下），而 `video_bitrate_mbps` 仍为60。这证明字段会随真实设置保存并下次加载保留，而非只在内存中。

> 用户现有旧配置 `fps=120, bitrate=60`（缺旧档位字段）：60 不精确等于当前推荐 Balanced55 的任一预设（30/55/110）。为避免把可能手输的60误改，本次迁移保留它并标记为 `custom`；用户只需在设置里点一次目标档位（如均衡/高画质），今后再改分辨率/帧率/编码就会自动跟随，无需重复修改。

## 2. 更新检查：修正地址与三态显示

### 根因

- 旧默认 `http://8.148.78.12/hasteclip/updates/` 返回404。实测服务器官网在 `/hasteclip/`，但清单实际在 **`http://8.148.78.12/updates/releases.win.json`**（HTTP200）：其最新发布版本就是 **1.0.7**，与当前相同。
- 旧逻辑把404映射为“可能还没有发布新版”的含糊文字，所以用户总看到“暂时无法检查更新”，即使实际已是最新。 
- 旧版本比较只是字符串 `v != current`（1.0.10会被误判旧于/不同于1.0.9）。

### 修复

`crates/app/src/settings.rs`：

- `default_update_server_url()` 改为 `http://8.148.78.12/updates/`；设置输入框 hint 同步。
- `upgrade_server_urls()` 迁移确切旧地址 `…/hasteclip`、`…/hasteclip/update`、`…/hasteclip/updates` 到新 `/updates/`；其它用户自定义 URL 保留。

`crates/app/src/update.rs`：

- 新增 `Status::Available(String)` 表示“服务器有新版本但便携/开发版不能自动覆盖”；不再把它混入 Failed。
- HTTP 清单检查成功：把清单版本与当前版本按数字段比较；当前 ≥ 最新 → `UpToDate`；最新 > 当前 → `Available(最新版本)`。版本号支持前置v、后缀（如-beta）、1.0.10数值比较。
- 404/其他HTTP错误/超时/DNS/网络失败均返回 `Failed`，以“检查更新失败：”开头，404明确写“服务器返回 HTTP 404，找不到更新清单 releases.win.json”；技术细节仍写日志。
- 清单无版本号/版本号不可解析也明确显示“检查更新失败：…”。

`crates/app/src/settings_ui.rs` About：

- `UpToDate` → **「已是最新版本（V1.0.7）。」**
- `Available(v)` → 「发现新版本 v（当前 V…）。当前为便携/开发版，请下载安装包更新。」
- `Failed(e)` → 原样错误文字并以 `.warn(true)` 渲染为橙色警示，不再是普通灰说明。

### 实机验证

- 最终 release + 有效隔离设置（旧错误URL `/hasteclip/updates/`）启动，自动迁移为 `http://8.148.78.12/updates/`，7秒内后台检查成功显示 **「已是最新版本（V1.0.7）。」**：[58-release-update-latest-v1.0.7.png](design/implementation/raw/58-release-update-latest-v1.0.7.png)。
- 最终 release + 不可达更新服务器（`http://127.0.0.1:9/...`）：橙色 **「检查更新失败：网络连接失败，或更新服务器暂时无响应。当前版本仍可正常使用，可稍后重试。」**：[59-release-update-error-state.png](design/implementation/raw/59-release-update-error-state.png)。
- 最终 release + 真实返回404的测试地址：橙色 **「检查更新失败：更新服务器返回 HTTP 404，找不到更新清单 releases.win.json。当前版本仍可正常使用，可稍后重试。」**：[60-release-update-http404-error.png](design/implementation/raw/60-release-update-http404-error.png)。
- Debug 有效副本同样验证过最新态 [51-update-uptodate-v1.0.7-valid.png](design/implementation/raw/51-update-uptodate-v1.0.7-valid.png) 与网络错误态 [50-update-error-state-debug.png](design/implementation/raw/50-update-error-state-debug.png)。

## 3. 构建与状态

- `cargo check -p hasteclip`：exit 0，6.64s。
- Debug build：exit0，28.3s。
- **最终 Release：exit0，256.6s；`target/release/hasteclip.exe` 72,564,224 字节；SHA-256 `C22C0CA429FB66276ABB050747BDCBE3292D083B16AC3AE143DA1C9E5686F2FB`。**
- 未运行完整 `cargo test`：之前已确认本机无法联网下载测试开发依赖 `hound`；改过的码率/版本比较测试断言已同步，运行验证以构建+release 实机为准。
- 隔离 release/debug 实例均已停止；正常版 PID **5344**，路径 `target/release/hasteclip.exe`，Responding。
- 正常版加载真实设置后自动持久化：`video_quality_preset=custom`、`video_bitrate_mbps=60`、`fps=120`、`resolution=P1440`、`update_server_url=http://8.148.78.12/updates/`、`auto_check_updates=true`；其它真实值 `theme=System`(显示浅色)、`screen_capture=duplication`、`save_sound=glass-dawn`(enabled=false) 保留。

## 4. 说明与边界

- 内置档位是相对当前推荐值的比例（较小×0.5、高画质×2），所以分辨率和帧率变化会同步档位及 Mbps；不会跨不同像素规模强制硬编码同一码率。
- Custom 与旧值不精确匹配时保持原数值，是避免猜测/覆盖用户手动设置的有意行为。
- 更新清单来自用户配置的 `http://8.148.78.12/updates/`；现在已是最新。以后服务器发布更高版本时会走 Available（便携/开发版提示下载）；已安装的 Velopack 版本走原有下载/重启流程，本次未实际发布新版本故仅验证了代码路径与当前最新/错误状态。
