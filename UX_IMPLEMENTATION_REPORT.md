# HasteClip 体验优化实施记录（第一批）

实施日期：2026-12-24　　基于：[UX_AUDIT_REPORT.md](UX_AUDIT_REPORT.md) 的 P0 / 快速高收益项

## 平台状态

Windows: 已修改、release 构建成功，并在隔离实例实测关键界面（实拍截图 `usability-audit/raw/60…73`）。  
macOS: 未修改、未构建、未运行（本批只改了 app 文案与 Windows 上能看到的行为；共享字符串理论上三端共用）。  
Linux: 未修改、未构建、未运行。

## 这一批实际完成了什么

### 1. 中文化：高频关键流程从“英文夹中文”改为一致中文

- **编辑器快捷键表**：整张表（播放器与编辑器两套）、标题、关闭按钮改为中文（`键盘快捷键`）；「拖动音量线」「Ctrl 滚轮」等按键列也改中文。修改在 `shell.rs`。实拍：`71-editor-shortcuts-cn.png`。
- **导入片段弹窗**：标题、说明、其它文件夹、HasteClip 导出文件、复制/移动、容量说明、按钮、空状态、动态摘要/游戏归类/“已导入过”全部中文化；导入设置下的导入说明也中文。修改在 `import_ui.rs`、`import_apps.rs`。实拍：`67-import-dialog-cn.png`、`66-library-settings-cn.png`。（保留 AMD Adrenalin、VALORANT 等品牌/游戏名，以及检测到的实际文件夹名。）
- **新建/重命名/删除合集**：侧栏入口 `新建合集`、弹窗标题/占位/按钮/空名校验、删除确认等中文化；错误匹配同步更新在云同步里。修改在 `library_view.rs`、`library.rs`、`collections.rs`、`cloud_sync.rs`。实拍：`60-new-home.png`、`61-new-collection-cn.png`、`62-new-collection-cn-error.png`。
- **采集源图层属性**：对话框标题 `屏幕画面`、页签 `屏幕画面 / 变换`、`完成`；变换中的位置/大小/旋转/左右镜像/上下翻转、重置按钮与提示全部中文；Fit/Fill/Stretch 选择文字改为 `适应 / 填充 / 拉伸`。修改在 `inspector_ui.rs`、`placement_ui.rs`、`canvas_ui.rs`。实拍：`72-source-dialog-cn.png`、`73-source-transform-cn.png`。
- **视频设置说明**：宽高比英文整句与链接改中文；不同缩放模式生成的提示改中文；帧混合 `Off / From N fps` 改为 `关闭 / 自 N fps 混合`，混合方式 Even/Soft 改 `均匀/柔和`；编码性能模式长标签缩短为 `高性能防丢帧（游戏 / 高刷）`，不再在窄控件里被截成长串。修改在 `settings_ui.rs`、`settings.rs`。实拍：`63-video-settings-optimized.png`。
- **编辑器/播放器**：顶部 `原始画质` 改为 `导出规格`；导出弹窗 `Aim for / Quality / File size / Fit under / Sound / Original / any bitrate` 改中文；播放器 tooltip（播放、静音、音量、时间切换）改中文；画面上 `Muted` 改 `已静音`；编辑器轨道的 `Muted / Not soloed / point(s)`、M/S 提示、混音提示改中文。修改在 `export_ui.rs`、`editor.rs`、`transport.rs`。实拍：`69-editor-after-ux.png`、`70-editor-export-cn.png`。
- **快捷键设置**：空快捷键的 `Off` 显示改为 `未设置`；监听时 `Press keys…` 改 `请按下快捷键…`。修改在 `shortcuts.rs`、`ui_kit.rs`。

### 2. 即时回放锁定态：从“一排小锁让你猜”改为可执行引导

- 设置→视频在捕获运行中顶部新增明确提示块：
  - `即时回放进行中，画面与编码设置暂时已锁定`
  - 说明“修改画质、帧率等设置前需要先停止即时回放。修改完成后，用右上角按钮重新开启即可。”
  - 仅回放运行时提供按钮 **「停止即时回放并编辑」**，点一下即停回放并立刻解锁本页，不需要先去猜顶栏小图标。
- 录制/推流或组合状态不提供误停按钮，只显示应先停止什么；`self.rec_state.words_zh()` 统一输出“即时回放 / 录像 / 直播推流”，锁提示不再出现 `clipping`。修改在 `settings_ui.rs`、`main.rs`。
- 实测：`64-video-settings-locked-banner.png` → 点击按钮 → `65-video-settings-after-stop-edit.png`，回放已停、设置恢复可编辑。

### 3. 高性能档位的性能代价终于直接写在帧率旁

- 未被锁定时，视频→帧率行新增随当前档位变化的提示：
  - 60 fps：`游戏优先档位：显卡编码占用较低，适合边玩边回放；需要更流畅的慢动作再考虑更高帧率。`
  - >60 fps：`边玩游戏边回放推荐 60 fps：更高帧率会明显增加显卡编码器负担，可能造成游戏掉帧或回放卡顿。`
- 提示依据是上一轮本机实测：1440p120 的 VCN 空闲约 58.6%，最终优化后 60 fps 约 28%；满载探针下 120 fps 仍有帧间隔 P95 翻倍。它不是硬性阻止选高帧率，用户仍可自行选择。
- 实拍：`63-video-settings-optimized.png`。

### 4. 更新失败不再把 HTTP 状态码当主文案

- `update.rs`：HTTP 检查失败时把原始错误完整写入日志，设置页显示中文原因：
  `暂时无法检查更新：更新服务器上没有找到版本清单，可能还没有发布新版。当前版本可正常使用，可稍后重试。`
  其它 4xx/5xx、超时、DNS/连接失败也分别转为中文说明；不再出现 `http status: 404` 作为界面主文案。
- `settings_ui.rs`：更新行移除了重复的「原项目发布页」按钮（保留下载首页、检查更新；项目仓库仍在开源许可行），减少三个相似入口的混淆。
- 实拍：`68-settings-app-update-friendly.png`（在无改动前的最终页面可见中文更新状态）。

## 验证

- `cargo check -p hasteclip`：成功（81.4 s，最终构建前仅又改了静态文案数组）。
- `cargo build --release --bin hasteclip`：最终构建成功，产物 `target/release/hasteclip.exe`。
- 最终 release 产物：71,549,952 字节，SHA-256 `B7B3FFC6DA9015A705793DBC6CEC652BA9D2878BBA1EB98DF9480A3B893C74B3`。
- 隔离实例：独立 `HASTECLIP_SETTINGS` 副本 + `HASTECLIP_LIBRARY` 测试库；真实 `%APPDATA%\hasteclip\settings.json` 和真实片段库未被 UI 测试写入。
- 实拍验证：中文新建合集/校验（60–62）、视频设置新提示（63）、锁定横幅与按钮（64–65）、中文导入（66–67）、新更新提示（68）、中文导出规格/弹窗（69–70）、中文快捷键表（71）、中文图层属性与变换（72–73）、最终构建的适应/填充/拉伸（74）。
- 测试结束后已停掉隔离实例，用真实设置重新启动正常版（PID 18104，当前仍为 60 fps 游戏优先档位）。
- 没有运行的性能回退风险：本批只改字符串、提示布局与按钮逻辑；未动采集/编码数据通路。此前性能版本的 release 构建与本批同一代码基线。

## 尚未纳入本批（下一批候选）

- 仍有英文/混合命名：`Scene 1 / Default / Screen / Microphone / Desktop / Other / Video / Mix / Display 1 (… main)` 等动态或默认名称；可做显示层映射或数据迁移，需同时更新相应测试。
- 顶栏在回放中挤出筛选文字、设置→应用把普通偏好与性能调试/服务器地址混排、导入弹窗列表的“unknown”游戏归类等。
- 首次进入编辑器三步提示、可见截图按钮、分享菜单分组、反馈不强制 GitHub、截图标注/打码、空库引导等 P1/P2 项。
- 由于未实际执行重命名/删除/真实分享上传等外部副作用操作，相关确认流程未在本次回归中重新点验（与审计阶段边界相同）。

## 主要修改文件

`crates/app/src/{shell,transport,import_ui,import_apps,library,library_view,collections,cloud_sync,placement_ui,inspector_ui,settings_ui,settings,export_ui,editor,update,shortcuts,ui_kit,main,canvas_ui}.rs`
