# HasteClip · Quiet Glass 第二轮反馈修复与测试记录

日期：2026-12-24　　上一轮：[QUIET_GLASS_IMPLEMENTATION_REPORT.md](QUIET_GLASS_IMPLEMENTATION_REPORT.md)

> 后续：用户选定试听编号 01 / 02 / 04 / 06，已重新内置；见 [EMBEDDED_SOUNDS_REPORT.md](EMBEDDED_SOUNDS_REPORT.md)。

## 平台状态

- **Windows：done。** 已改共享界面代码、编译 release 并从隔离实例真实打开逐项点击复测；最终 release 构建成功。数值输入、颜色面板宽度、声音文件选择在 Windows 实机验证。
- **macOS：written only，未编译、未运行。** 本轮改动为共享 Rust UI（settings/sources/onboarding/sound），`sounds_dir` 的隔离环境变量仅在测试时设置；本机没有 macOS 工具链，不能声称验证通过。
- **Linux：written only，未编译、未运行。** 同上，音频文件选择、字体和滚动布局需在 Linux 上另行验证。

## 1. 用户本轮反馈与完成情况

### A. 主内容区要占满/全拉伸，不能到某个最大宽度后两边空白

**完成。**

- `settings_ui.rs` 删除 `COLUMN=860` 的中心内容上限：`settings_content` 直接用 `avail` 宽（`pad_x=0`），不再 `avail.min(860)`；`naming_page` 也直接用可用宽度。
- 因此设置→视频、即时回放、片段库、快捷键等所有设置页的卡片/行都从内容区左边一直延伸到右边（保留 24px 页面右边距给滚动条/呼吸空间）。
- `voice_review.rs` 原来 `ui_kit::page(...,720.0)` 的上限改为无限，语音样本页同样随窗口拉伸。
- 片段库在原实现里已经按可用宽度排卡片：1543 宽真实运行显示 4 列铺满（截图34）；采集源原本就使用可用空间，截图27/31等可见整页填满。
- 仍有意保持固定宽度的只有**模态小对话框**（可读行宽）和**编辑器导出侧栏/采集源调色侧栏**这类工具侧栏，主内容区域不再留大块空白。

证据：[27-round2-wide-settings-full-width.png](design/implementation/raw/27-round2-wide-settings-full-width.png)（1543 宽设置页，右侧不再留 170px 空区）；[34-round2-wide-library.png](design/implementation/raw/34-round2-wide-library.png)。

### B. 右边调色栏太靠右/贴边

**完成，并记录了两次定位迭代。**

根因不是 `color_rect` 本身：`ui_kit::scroll` 会先把滚动内容区向右扩一个 `PAGE_MARGIN=24` 的滚动条 gutter，原来的 `set_max_width` 提示没有约束住这个调色面板里的固定宽控件，导致整个面板实际画成约 314px 而不是290px，右侧边缘被窗口裁掉，控件也溢出。

修复（`sources_ui.rs`）：

- 在 `color_grade_panel` 内使用独立的有界 `new_child(UiBuilder.max_rect(...))`，宽度固定为传入的 `color_rect.width()`（宽布局290px），所有内容真的被限制在这张卡里；
- 面板外壳用 `CARD_RADIUS` 20px 圆角并增加细描边；
- 「快捷工具」行由 `horizontal` 改为 `horizontal_wrapped`：在290px侧栏里「预设/按住对比」一行、过曝斑马线自动折到下一行，不再被右边切掉；
- 面板右边界由外层页面留出 24px 右边距（宽布局实测可见右侧完整留白）。

证据：

- 修复前/中间失败尝试保留为 `debug-round2-color-panel-before-width-fix.png`、`debug-round2-color-panel-first-fix-still-clipped.png`；
- **修复后** [31-round2-color-panel-fixed-v2.png](design/implementation/raw/31-round2-color-panel-fixed-v2.png)（1543宽）；
- **用户截图相近宽度复测** [33-round2-color-panel-fixed-1185.png](design/implementation/raw/33-round2-color-panel-fixed-1185.png)（实际窗口1187×737）：右侧调色卡完整显示、右边有24px留白、复选框/字段都不再截断。

> 注：33是修好宽度与数字输入、但尚未合并最后「删除定格」改动时的 debug 截图；最终 release 的定格按钮已消失，见35。

### C. 右侧调色参数要能直接改，不要只能拖滑动条

**完成。**

- `sources_ui.rs` 的颜色参数行右侧由纯文本数值改为 `ui_kit::ValueField`（真实数字输入框，带 `∨` 菜单和默认值）。
- 覆盖全部调色数值：曝光(EV)、HDR亮度补偿(EV)、亮度、对比度、Gamma、高光、阴影、白色色阶、黑色色阶、RGB红绿蓝、色温、色调、自然饱和度、饱和度、锐化/清晰度、暗角。
- 点击数字框直接选中当前值；只接受数字/负号/小数点；回车、Tab或点击外面应用；Esc撤回；超出范围自动夹到范围；↑↓/下拉可选「默认」；原滑块仍然保留，两套输入双向同步，标签/滑块双击恢复默认仍可用。
- 说明文字更新为「右侧数字点一下即可直接输入，回车应用；滑块用于拖动预览，双击参数名/滑块恢复默认。」
- 实测：鼠标点击曝光数字框，输入 `-0.75` 并回车后，字段显示 `-0.75 EV`，滑块位置实际移动，「应用并保存 / 撤销修改 / 重置默认」从禁用变为可用；证明不是只改显示文本。证据：[31…](design/implementation/raw/31-round2-color-panel-fixed-v2.png) → [32-round2-color-numeric-edit-committed.png](design/implementation/raw/32-round2-color-numeric-edit-committed.png)。

> 自动化输入 `-0.75` 时使用了 CUA 的 paste，因此本次会话的系统剪贴板被测试值覆盖（此前也已有自动化测试覆盖剪贴板的记录）；未发送到任何外部账户。

### D. 首启向导里，打开保存回放提示音后能试听、加载新提示音

**完成。**

- `onboarding.rs` 第二步「保存片段时播放提示音」开启后，下面显示可用的声音控件：
  - **提示音效**下拉：选择已加载的自定义提示音；无自定义时显示「尚未添加提示音」并说明「自带的两段音效已移除，只使用你加载的声音。」
  - **试听**按钮：有真实选中的自定义文件时可用，点击调用真实 `sound::play(..., recorded=false)` 本地播放；空状态禁用。
  - **加载提示音…**按钮：打开原生文件选择器，支持 MP3/WAV/OGG/OPUS/FLAC/M4A/AAC/WMA；通过 `sound::add_custom` 校验解码、复制到用户声音目录、选中并自动试听一次。
  - 提示音音量滑块：保留；松开时以当前音量试听；同时保留该声音「同时录进片段音轨」的后续设置控制（在设置页里）。
- 普通「设置→即时回放→保存提示音」区也同步改成明显可见的 **试听 / 加载提示音…** 按钮，不再只藏在音效下拉菜单的「添加自定义音效…」里。

实测证据：

- [24-round2-onboarding-step2-sound-off.png](design/implementation/raw/24-round2-onboarding-step2-sound-off.png)：声音开关关闭时无额外控件；
- [25-round2-onboarding-step2-sound-on-empty.png](design/implementation/raw/25-round2-onboarding-step2-sound-on-empty.png)：打开后显示提示音效、禁用试听、可用加载按钮；
- [26b-round2-onboarding-step2-sound-loaded.png](design/implementation/raw/26b-round2-onboarding-step2-sound-loaded.png)：用真实 Windows「打开」文件对话框选中本次生成的测试 WAV `gentle-ding.wav` 后，下拉显示 `gentle-ding`、「试听」由灰变可用；文件复制到 `usability-audit/sounds/gentle-ding.wav`，加载时自动试听调用无报错/无 panic。
- 第一次文件选择因 UIA 填入后立刻调用不确定导致未载入，保留为 `debug-round2-sound-load-not-completed.png`；重新打开→确认文件名UIA值→Invoke提交后成功，不是功能未实现。

### E. 把两个自带提示音删掉（用户觉得像猪叫、难听）

**完成。**

- `sound.rs`：`BUILTIN` 从两个（`horse` / `chime`）改为空；移除 `include_bytes!("../assets/sounds/horse.ogg")`；移除合成的 `chime()`；`pcm` 不再对未知 id / `horse` / `chime` 回退到内置声音，只接受真实用户加载的 `file:<path>`；空字符串直接静音且不解码。
- 删除资产 `crates/app/assets/sounds/horse.ogg`（该目录现在没有内置提示音）。
- `SaveSound::default()` 的 `sound` 从 `"horse"` 改为空字符串；默认仍 `enabled=false`。
- `settings.rs::upgrade_save_sound`：旧设置里的 `horse`/`chime` 或其它未知非文件 id → 若已有自定义提示音选第一个；否则清空选择并把 enabled 设 false。不会在升级后突然播放一个已删除的猪叫/旧音效。
- 设置页和向导都不会再列出 Horse/Chime。
- 最终 release 以含旧 `horse` 的隔离设置启动：打开保存提示音后显示「尚未添加提示音」、试听禁用、加载按钮可用，见 [36-round2-release-builtins-gone.png](design/implementation/raw/36-round2-release-builtins-gone.png) 和较早的 [29-round2-settings-sound-builtin-removed.png](design/implementation/raw/29-round2-settings-sound-builtin-removed.png)。

### F. 追加需求：删除「1秒后定格画面」功能

**完成（在构建最终 release 前已合并并复测）。**

- 删除调色面板里的「1秒后定格画面 (F8)」按钮，以及运行中的「将在 x 秒后定格」「已定格画面 / 恢复实时预览」全部 UI 分支。
- 删除 `SourcesView.frozen_preview` 和 `SourcesView.freeze_capture_at` 字段；删除 `pull_preview` 里 F8 切换、延时抓取冻结帧、优先返回冻结帧的代码路径。调色始终看实时预览。
- F8 的普通键盘映射仍保留在通用按键表（用于用户可绑定的其它快捷键），但它不再有“定格调色画面”的行为。
- 最终 release 复测：[35-round2-release-color-no-freeze.png](design/implementation/raw/35-round2-release-color-no-freeze.png) 面板无定格按钮；在调色打开时向实际 release 按 F8、等待1.3秒，界面未出现已定格/恢复实时预览字样，预览保持实时。

## 2. 本轮修改文件

| 文件 | 本轮改动 |
| --- | --- |
| `crates/app/src/settings_ui.rs` | 去掉设置内容中心上限；声音设置行显示自定义/空状态、显式试听与加载按钮；移除旧 BUILTIN 菜单依赖（循环保留但为空）；加载成功自动启用。 |
| `crates/app/src/voice_review.rs` | 语音样本页去掉720px宽度上限。 |
| `crates/app/src/sources_ui.rs` | 调色面板有界子布局+290px固定内容宽+圆角描边；快捷工具行换行；全部数值参数改可编辑 ValueField；删除定格按钮/状态/定时器/F8调色行为；移除二字段。 |
| `crates/app/src/onboarding.rs` | 第二步新增自定义提示音选择、试听、加载、音量试听；加载文件对话框与错误 toast；移除对旧内置的依赖。 |
| `crates/app/src/sound.rs` | `BUILTIN=[]`；移除 horse 资源与 chime 合成；不再回退；空音不播放不预载；增加测试环境 `HASTECLIP_SOUNDS_DIR` 以便隔离测试。 |
| `crates/app/src/settings.rs` | SaveSound 默认空字符串；旧内置音设置迁移为自定义首项或空并关闭。 |
| `crates/app/assets/sounds/horse.ogg` | 已删除。 |

## 3. 编译与测试

- `cargo check -p hasteclip`：逐次检查；最终合并删除定格后 exit 0（6.8s左右）。
- Debug builds：多次成功（每轮约25s增量缓存），用于快速逐项 UI 回归。
- **最终 Release：exit 0，262.3s，`target/release/hasteclip.exe` 71,636,480 字节，SHA-256 `6222996976C29731CA8742ADA81096FC89E3CAA4D4BB2C564591A6B340D3F6A0`。**
- 运行时测试使用 debug 候选（1543宽、1187宽）及最终 release 隔离实例；未触碰真实用户片段库。测试加载的 WAV 只写到 `usability-audit/sounds/`，没有把猪叫或测试音复制到真实用户 `%APPDATA%` 的声音目录。
- Windows 临时测试窗口、文件对话框和隔离实例均已关闭；正常版已用真实设置恢复启动，PID **21120**，路径 `target/release/hasteclip.exe`，响应正常。

## 4. 当前真实设置（仅读取，不覆盖）

恢复正常版后读到的真实设置：`theme=System`（按 Quiet Glass 规则显示 Light）、`fps=120`、`blend_fps=0`、`auto_start_buffer=true`、`output_dir=E:\录制\HasteClip`、`fps/码率等为用户当前值`。这轮测试没有改写这些值。

真实的 `save_sound` 磁盘旧值为 `{"enabled":false,"sound":"chime",...}`（禁用状态）。正常版加载时 `upgrade_save_sound` 已在内存将旧内置音清空；界面显示「尚未添加提示音」，禁用状态不会播放。旧字符串只能算旧配置文件里的遗留字段，已无任何可播放的内置音频；下次真实设置保存会写回清理后的空值。

## 5. 已知边界

- 调色面板宽布局固定290px（含圆角和内边距），它是工具侧栏，不参与主内容“全拉伸”；在窄于一列阈值时会随整页纵向滚动。用户给的两档实测宽度（1187与1543）都不贴边且不裁切。
- 直接数值输入沿用项目既有的 `ValueField`：无鼠标滚轮灵敏度问题，滑块仍可拖动预览。输入可被范围限制，例如曝光是 -2.00..2.00 EV；越界不会导致异常。
- 音频试听需要系统有默认输出设备；测试环境存在设备且加载/调用无错误。由于 CUA 不能“听”音频，本报告只声称实际调用了播放路径、无报错/崩溃，以及到文件对话框加载后按钮启用；不声称人工听觉质量评测。测试 WAV 是本次合成的短促温和提示音，只作加载验证，不随软件打包。
- macOS/Linux 仍未编译运行。
