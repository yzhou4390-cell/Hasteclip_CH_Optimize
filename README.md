<div align="center">
  <img src="crates/app/assets/icon-1024.png" width="120" alt="HasteClip CH Optimize">
  <h1>HasteClip CH Optimize</h1>
  <p><strong>基于 HasteClip 的非官方中文优化版 · Windows 优先</strong></p>
  <p>
    <a href="https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/releases/latest"><img src="https://img.shields.io/github/v/release/yzhou4390-cell/Hasteclip_CH_Optimize?label=release" alt="Latest release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/yzhou4390-cell/Hasteclip_CH_Optimize" alt="License: GPL-3.0"></a>
    <a href="https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/stargazers"><img src="https://img.shields.io/github/stars/yzhou4390-cell/Hasteclip_CH_Optimize" alt="Stars"></a>
  </p>
  <p>
    <a href="https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/releases/latest"><b>下载最新版本</b></a> ·
    <a href="#功能与优化">功能与优化</a> ·
    <a href="#下载与更新">下载与更新</a> ·
    <a href="#从源码构建">从源码构建</a> ·
    <a href="#许可协议与二次开发声明">许可与归属</a>
  </p>
</div>

> **非官方声明**
>
> 本项目是 [HasteClip](https://github.com/HasteClip/hasteclip) 的二次开发版本，原作者为 Kaillr。它不是 HasteClip 官方发行版，也不代表原项目或原作者对本项目的认可或背书。
>
> 原项目地址：<https://github.com/HasteClip/hasteclip>
>
> 本项目保留原项目的 GPL 许可、版权声明、来源链接和商标说明。修改部分同样以 **GNU GPL v3 或更高版本**发布。详见 [许可协议与二次开发声明](#许可协议与二次开发声明) 和 [NOTICE.md](NOTICE.md)。

## 项目简介

**HasteClip CH Optimize** 是基于 HasteClip 的中文优化版本。HasteClip 是一款用 Rust 编写的桌面即时回放录制与剪辑工具：持续保留最近一段时间的画面，按下快捷键即可保存为片段，内置剪辑、导出和分享工具。

本版本在不改变 HasteClip 核心使用方式的前提下，重点做了以下方向的工作：

- 全中文化，包括片段库、日期、操作栏、右键菜单、Toast、分享对话框和导出规格面板
- 性能体检与本机实时数据展示
- 编码性能模式和硬件编码路径优化
- 片段库容量上限与自动循环清理
- 保存提示音调整
- 实时调色与滤镜调整
- HEVC（H.265）录制、播放、剪辑与导出
- 导出规格面板布局与自定义码率上限修复
- 更新源改为 GitHub Releases，自动检查与后台下载

> 当前首个发布版（v1.0.8）以 **Windows** 为主要平台，并已在 Windows 上做了实机录制、播放、剪辑和更新相关验证。macOS 和 Linux 的源码随仓库提供，但本版本没有在对应系统上完成实机验证；macOS 的正式发布还需要原项目所用的签名证书。请不要把 Windows 构建产物当作 macOS/Linux 安装包使用。

## 功能与优化

### 全中文界面

- 片段库日期：`今天`、`昨天`、`12月29日 周二`，跨年显示年份
- 卡片标题：`录制 09:46:20`、`截图 09:46:20`
- 选择栏、右键菜单、移动/删除/重命名/收藏/复制等操作后的 Toast
- 分享链接对话框、上传进度、剩余时间和主要错误提示
- 查看器与底部操作栏中的零散英文提示
- 采集源中“画面图层”、分组和预览区的右键菜单、子菜单、悬停提示及操作 Toast 完整中文化
- 导出规格面板：`原始编码`、`编码格式`、`画质`、`导出规格`等文案
- 通用下拉框 `Custom / Custom…` 改为 `自定义 / 自定义…`

英文搜索词仍然兼容：搜索 `screenshot`、`recording` 或文件名仍然能找到对应片段；界面上的 `Desktop` 文件夹显示为 `桌面`，磁盘目录名保持不变。

### 性能体检 · 本机实时数据

- 设置页新增“性能体检 · 本机实时数据”，展示本机 GPU、编码引擎和当前录制负载等实时读数
- 保留 HasteClip 原有的编码诊断日志，并配合片段保留性能数据
- 用于判断帧率、分辨率、码率、编码模式和编码器对显卡视频编码引擎的影响

### 编码性能模式优化

- 优化 Windows Media Foundation / AMD VCN 硬件编码路径
- 高性能防丢帧模式现在保留低延迟编码策略，减少编码器持帧时间
- 调整编码队列与高帧率下的处理方式，改善高帧率录制时的丢帧表现
- 在高帧率录制开始前预热 GPU 帧转换器，并复用硬件编码器的输出样本，减少启动瞬态与队列堆积造成的掉帧；高性能防丢帧模式使用半秒输入队列
- 码率档位、分辨率、帧率与编码格式联动，切换时按编码类型重新计算推荐码率
- 实测和诊断记录见仓库中的 [OPTIMIZATION_REPORT.md](OPTIMIZATION_REPORT.md)

### HEVC（H.265）

- 设置 → 视频 → 视频编码中新增 **HEVC** 选项
- Windows 上优先使用显卡 HEVC 硬件编码器；不可用时回退到系统软件 HEVC 编码器；再不可用时回退 H.264 并提示原因
- 新增 `hvcC` / `hvc1` MP4 封装与索引，支持 HEVC 片段直接播放和剪辑
- 导出菜单支持 HEVC，也支持把 HEVC 片段导出为 H.264
- HEVC 与 H.264 之间按码率效率换算；直播推流仍固定使用 H.264
- Windows 实机已验证 `AMDh265Encoder` 硬件 HEVC 编码与 `HEVCVideoExtensionEncoder` 软件 HEVC 编码
- macOS、Linux 的 HEVC 录制/解码代码已写入，但未在对应平台编译、运行验证；详见 [HEVC_REPORT.md](HEVC_REPORT.md)

### 片段库循环删除 / 自动清理

- 片段库支持设置总容量上限
- 超过上限时，按保留规则自动清理旧片段，最新片段和正在使用的文件不会被误删
- 清理动作在后台执行，超过上限且暂时不能清理时给出说明
- 原有的手动“释放空间”功能保留

### 保存提示音

- 调整了片段保存时的提示音选项与默认声音
- 保留自定义提示音文件的能力
- 相关变更记录见 [EMBEDDED_SOUNDS_REPORT.md](EMBEDDED_SOUNDS_REPORT.md)

### 实时调色与滤镜

- 保留并调整实时调色（Color Grade）面板，包括防过曝、亮度、对比度和三色 RGB 等调节
- 调色预设可在设置、引导页和采集源中查看和使用
- 支持复制/粘贴调色方案 JSON
- macOS 和 Linux 的系统级能力取决于各自的采集后端；当前 Windows 构建经过本机验证

### 导出规格与码率限制

- 修复导出规格面板贴边、圆角被裁切以及窄窗口下两栏重叠的问题
- 自定义码率上限不超过当前输出规格对应的源码率，且仍受 300 Mbps 的界面总上限约束
- 保留精确码率的“原始”选项；码率未知时不会因为读不到码率而锁死输入
- 具体记录见 [LOCALIZATION_AND_EXPORT_REPORT.md](LOCALIZATION_AND_EXPORT_REPORT.md)

### 其他保留和优化的功能

- 原有即时回放、录制、截图、直播推流、帧混合、多音轨、摄像头、网页/文字图层
- 片段库按日期、游戏和合集管理，支持搜索、回收站和导出
- 非破坏性剪辑：逐帧裁剪、分割删除、撤销重做、多轨音量曲线、裁剪与导出
- 原项目的屏幕捕获方式说明、快捷键、主题和录制参数设置

## 下载与更新

### 下载

请从本项目的 GitHub Releases 下载：

<https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/releases/latest>

首个版本 **v1.0.8** 提供：

- `HasteClip-win-Setup.exe`：Windows 安装程序（当前用户安装，无需管理员权限）
- `HasteClip-win-Portable.zip`：Windows 便携版
- `HasteClip-1.0.8-full.nupkg`：Velopack 完整更新包
- `releases.win.json`：Velopack 更新清单
- 其他由发布脚本生成的增量包与清单文件（如有）

安装包目前没有代码签名证书。Windows 首次运行时可能显示 SmartScreen 提示；请确认文件来自本项目的 GitHub Releases 页面。macOS 和 Linux 包当前不在首个发布的验证范围内。

### 自动更新

本版本**固定使用本项目 GitHub Releases 作为更新源**：

```text
https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/releases/latest/download/
```

- 启动后自动在后台检查更新，之后按固定间隔继续检查
- 新版本自动下载；退出程序时安装，也可在顶部“Update ready”按钮处立即重启安装
- 设置中不再显示“在线更新服务器地址”和“启动时自动检查更新”开关，也不提供关闭自动检查的 UI
- 更新包通过 Velopack 的 `releases.win.json` 清单读取；不需要 GitHub 个人访问令牌

> 如果所在网络无法访问 `github.com`，自动更新会失败。请先确认可以通过浏览器访问 GitHub Releases，或自行准备可用的网络代理。更新器不会携带 GitHub 登录凭据，因此本项目仓库必须是公开仓库。

## 从源码构建

### 环境

- Rust stable（edition 2024）
- Windows：Visual Studio C++ 构建工具、WebView2（Windows 11 通常已安装）
- FFmpeg：编辑、缩略图、探测和导出需要 `ffmpeg` / `ffprobe`；官方发布脚本会把 FFmpeg 放在程序旁边
- Linux/macOS：还需要原项目 [README 的构建说明](https://github.com/HasteClip/hasteclip#building-from-source) 中列出的系统依赖

### 构建

```powershell
cargo build --release -p hasteclip
```

产物在 `target/release/hasteclip.exe`。要制作安装程序和更新包：

```powershell
dotnet tool install -g vpk --version 1.2.161
pwsh scripts/release.ps1 -Version 1.0.8
```

`scripts/release.ps1` 会生成 `Releases/`，包含 Windows installer、Portable zip 和 Velopack 更新包。

### 更新源与构建来源

默认更新地址由 `crates/app/src/update.rs` 决定：

- 没有覆盖时使用本项目：`yzhou4390-cell/Hasteclip_CH_Optimize`
- GitHub Actions 构建时读取 `GITHUB_REPOSITORY`
- 本地构建可以设置 `HASTECLIP_UPDATE_REPO=owner/repo` 临时改用别的仓库

设置文件中的旧 `update_server_url`、`auto_check_updates` 仅用于兼容旧版本加载；读取后会自动被更新成本项目的 GitHub Releases 地址和自动检查开启状态。

## 项目结构

- `crates/app`：HasteClip 应用主程序、设置、片段库、播放器、剪辑器、更新器
- `crates/capture`：屏幕/窗口采集、音频、编码、解码、MP4/MOV 封装
- `crates/media`：媒体探测、导出与转码
- `scripts/`：发布、Linux/macOS 打包和下载统计脚本
- `.github/workflows/`：CI 检查与 Release 工作流
- `docs/`：原项目文档和截图资源

## 许可协议与二次开发声明

### 许可证

本项目沿用上游 HasteClip 的许可证：

**GNU General Public License v3.0 or later (GPL-3.0-or-later)**

完整许可证文本见 [LICENSE](LICENSE)。分发本软件或其修改版本时，必须保留许可证、版权声明和来源说明，并按 GPL 提供相应源代码。

### 二次开发声明

- 原项目：**HasteClip**，作者 **Kaillr**，仓库：<https://github.com/HasteClip/hasteclip>
- 本项目：**HasteClip CH Optimize**，由 `yzhou4390-cell` 维护，是该项目的**非官方中文优化/二次开发版本**
- 上游代码的版权归原作者及贡献者所有
- 本项目的修改、中文文案和新增优化同样按 GPL-3.0-or-later 发布
- 原项目的名称、标识、图标和商标说明仍归原项目所有；本项目的界面标题使用 “HasteClip CH Optimize” 以区分上游版本
- 本项目没有使用官方签名证书，不代表 HasteClip 官方发布或得到官方认可

完整归属说明见 [NOTICE.md](NOTICE.md)，上游的商标说明见 [TRADEMARKS.md](TRADEMARKS.md)。

### 反馈与问题

- 本项目 Issues：<https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/issues>
- 原项目 Issues：<https://github.com/HasteClip/hasteclip/issues>
- 本项目的快捷键、打包、中文文案和新增功能问题，请提交到**本项目** Issues；与上游共同的使用问题也可以参考原项目文档

本项目的反馈菜单、Bug 报告和功能建议链接均已指向本项目仓库；原项目仓库链接保留在设置 → 应用 → 开源协议与二次开发声明中。

## 致谢与原项目资源

- 感谢 **Kaillr** 及 HasteClip 贡献者开源 HasteClip
- 原项目文档：<https://github.com/HasteClip/hasteclip>
- [FFmpeg](https://ffmpeg.org)（GPL）及 FFmpeg 许可证文件
- [OBS Studio](https://obsproject.com) 的游戏捕获 Hook（GPL-2.0-or-later）
- [Hanken Grotesk](https://fonts.google.com/specimen/Hanken+Grotesk)（SIL Open Font License）
- 原项目 `docs/` 中的截图与文档资源用于说明上游功能

## 开发工具

本项目的二次开发、测试和文档整理在 **DeepSeek Harness (dsh)** 的辅助下完成。

[![](https://img.shields.io/badge/powered_by-dsh-4D6BFE?style=flat-square&logo=deepseek&logoColor=white)](https://github.com/deepseek-ai/deepseek-harness)

## 已知限制

- 当前首个发布版以 Windows 为主要验证平台；macOS/Linux 未实机验证
- GitHub 自动更新需要能访问 `github.com` 资源域名；在无法访问 GitHub 的网络中可能失败
- HEVC 不会提高显卡硬件编码器的实时吞吐量；高分辨率、高帧率下仍受硬件 VCN/NVENC/Quick Sync 能力限制
- 首次运行安装包可能出现 Windows SmartScreen 提示；本项目当前没有 Windows 代码签名证书
- 流媒体推流仍固定使用 H.264
- AV1 编码录制尚未加入；AV1 的后续计划另行评估
