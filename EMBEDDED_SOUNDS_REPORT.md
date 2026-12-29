# HasteClip · 内置提示音（01 / 02 / 04 / 06）实施与验证记录

日期：2026-12-24

## 平台状态

- **Windows：done。** 四个选定的 WAV 母带已嵌入 `hasteclip` 可执行文件；`cargo check -p hasteclip` 成功；最终 release 构建成功（258.6 s），用隔离实例真实打开设置→即时回放→保存提示音，确认默认迁移、四段菜单和试听按钮；正常版已恢复运行。
- **macOS：written only，未编译、未运行。** `sound.rs`、设置和向导对四段内置音的枚举/解码是共享代码；`include_bytes!` 资源三端共用。本机没有 macOS 工具链，不声称实机验证。
- **Linux：written only，未编译、未运行。** 同上。

## 1. 最终内置的四段提示音

来自用户试听后选择的编号：

| UI 顺序 | 内置 id | 显示名称 | 资源 | 时长 | 来源试听编号 |
| ---: | --- | --- | --- | ---: | --- |
| 1 | `glass-dawn` | 玻璃晨露 | `crates/app/assets/sounds/glass-dawn.wav` | 1.120 s | 01 |
| 2 | `warm-mallet` | 暖木轻叩 | `crates/app/assets/sounds/warm-mallet.wav` | 0.950 s | 02 |
| 3 | `starlight-arp` | 星光琶音 | `crates/app/assets/sounds/starlight-arp.wav` | 1.200 s | 04 |
| 4 | `soft-success` | 轻声完成 | `crates/app/assets/sounds/soft-success.wav` | 1.450 s | 06 |

没有选择的 **03 气泡跃起**、**05 绒光风铃** 仅留在 `sound-candidates/` 试听目录，不嵌入软件。旧 `horse.ogg` / 合成 `chime` 依旧已删除，不会重新出现在菜单或播放。

资源为试听稿中经检查的 48 kHz、16-bit 立体声 PCM 母带，共约 906 KB；四段都是原创 NumPy 合成，不含第三方采样。

## 2. 代码改动

### `crates/app/src/sound.rs`

- `BUILTIN` 由空改为按顺序的四项：`glass-dawn` / `warm-mallet` / `starlight-arp` / `soft-success`，显示中文名。
- `include_bytes!("../assets/sounds/….wav")` 四个资源直接进入可执行文件；`builtin_audio(id)` 映射到静态字节。
- `pcm(sound)`：
  - 四个内置 id → `decode(Source::Bytes(bytes))`（仍走原 FFmpeg 解码缓存，输出48 kHz stereo f32，最多5秒）；
  - `file:<path>` → 仍解码用户自定义文件；
  - 空字符串 / 旧 `horse` / 旧 `chime` / 未知 id → 返回 Err、不播放、不回退；不会把旧猪叫重新带回来。
- `play/preload` 空 id 早退保留；`HASTECLIP_SOUNDS_DIR` 隔离测试支持保留。
- 单元测试改为检查4个新内置 id 顺序、名称/解码结果非静音/不削波且时长合理，并确认旧 `horse` / `chime` 仍 Err。注：`cargo test` 全套因环境无法下载测试依赖 `hound` 仍未能编译，实际解码用 FFmpeg 管道复现 + release UI 点击验证（见下）。

### `crates/app/src/settings.rs`

- `SaveSound::default().sound` = `"glass-dawn"`，`enabled` 仍默认 `false` —— 默认新安装开启提示音后是柔和的玻璃晨露，不会突然大声播放。
- `upgrade_save_sound`：新四内置 id 或 `file:` 视为有效保留；旧 `horse`/`chime`、空值或未知非文件 id 迁移到 `"glass-dawn"`。用户真实设置里 `enabled=false`、旧 `chime` 的禁用状态在本次启动后保留 `enabled=false`，不会自动播放。

### `crates/app/src/settings_ui.rs`

- 「提示音效」当前名称先匹配四个中文内置名，再匹配自定义名。
- 下拉菜单重新列出四个内置音（带选中勾），其后分隔显示自定义音效（使用/移除）和「添加自定义音效…」。
- 选择内置音会 preload 并试听；显式「试听」「加载提示音…」按钮继续保留。
- `ready` 同时认可四个内置 id 和真实自定义文件。
- 删除选中的自定义提示音时回退到默认 `glass-dawn`，不再强制关闭开关。

### `crates/app/src/onboarding.rs`

- 首启向导第二步的声音下拉同步列出四个中文内置音 + 自定义音。
- 默认选中「玻璃晨露」，试听按钮对内置音可用。
- 说明文案改为「内置四段原创柔和提示音，也可以加载自己的声音。」移除旧的“自带两段已移除”的临时说明。
- 加载自定义音后仍自动选中并试听一次，与内置音共存。

## 3. 验证

### 构建

- `cargo check -p hasteclip`：exit 0，8.8 s。
- Debug build：exit 0，24.7 s。
- **最终 Release build：exit 0，258.6 s。**
- 最终 `target/release/hasteclip.exe`：**72,550,400 字节**，SHA-256 **`B6AB1BF8BF1C68EB09E2181108C5704297B564767138CF8C9CCC34FBEA3F958E`**。相比上一轮 71,636,480 字节增加约 914 KB，与嵌入资源规模一致。

### 解码验证（不依赖人工听感）

用 release 同目录 FFmpeg、完全复现 `sound::decode(Source::Bytes)` 的 `pipe:0 → f32le stereo 48k` 路径读取四个实际嵌入的 WAV：

| 资源 | 字节 | 解码后 | f32 peak | f32 RMS | finite | stderr |
| --- | ---: | ---: | ---: | ---: | --- | --- |
| glass-dawn.wav | 215,084 | 1.120 s stereo | 0.700 | 0.156 | all true | 空 |
| warm-mallet.wav | 182,444 | 0.950 s stereo | 0.700 | 0.168 | all true | 空 |
| starlight-arp.wav | 230,444 | 1.200 s stereo | 0.700 | 0.141 | all true | 空 |
| soft-success.wav | 278,444 | 1.450 s stereo | 0.700 | 0.107 | all true | 空 |

无截断、无报错、无静音；源母带无 fullscale 削波样本。

### 实机 UI 验证

- **最终 release 隔离实例**（1187×737，浅色，设置含旧 `horse`/`chime` 的旧测试副本）：
  - 打开设置→即时回放，打开提示音开关后默认显示 **「玻璃晨露」**，而不是旧 `Horse/Chime`；试听按钮可用，点击后应用保持响应（截图 [40-round3-release-builtin-default.png](design/implementation/raw/40-round3-release-builtin-default.png)）。
  - 展开提示音下拉：正好列出 **玻璃晨露 / 暖木轻叩 / 星光琶音 / 轻声完成** 四项，底部仍有「添加自定义音效…」（截图 [41-round3-release-four-builtins.png](design/implementation/raw/41-round3-release-four-builtins.png)）。
- Debug 候选同样实测：旧 `horse` 设置启动后开启提示音显示「玻璃晨露」（截图 [37-round3-settings-new-builtin-default.png](design/implementation/raw/37-round3-settings-new-builtin-default.png)）；下拉四项（[38-round3-settings-four-builtins-menu.png](design/implementation/raw/38-round3-settings-four-builtins-menu.png)）；真实点击依次选过「暖木轻叩」「星光琶音」「轻声完成」，标签均更新、应用不崩溃（最后状态截图 [39-round3-settings-soft-success-selected.png](design/implementation/raw/39-round3-settings-soft-success-selected.png)）。
- 选择内置项时实际调用 `preload` 和 `play`；解码路径经上表独立验证。CUA 不能“听”声，因此不声称人工音质评分，只确认加载/解码/调用与响应无异常。
- 普通设置中「试听 / 加载提示音…」按钮与向导的新内置列表均已写入同一构建；自定义文件加载路径沿用前一轮已实测的代码，没有删除用户自加声音。

## 4. 当前机器状态

- 隔离 release 测试实例已停止；正常版已恢复：PID **11860**，`target/release/hasteclip.exe`，Responding，真实输出目录与用户设置未覆盖。
- 真实设置当前（仅读取）：`theme=System`（显示 Light）、`fps=120`、`blend_fps=0`、`auto_start_buffer=true`、`output_dir=E:\录制\HasteClip`、`save_sound.enabled=false`。磁盘旧 `sound` 仍是上一轮遗留空串/旧值；正常进程加载时已迁移到 `glass-dawn`，下次真实设置保存会写回。即使迁移到新默认，`enabled=false` 不会播放。
- 试听稿 `sound-candidates/` 保留，包括未被选中的03/05；方便以后想换时继续听。
