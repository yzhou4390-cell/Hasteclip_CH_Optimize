# GitHub Releases 更新说明

## 平台状态

```
Windows: done；默认更新源已改为本项目的 GitHub Releases，自动检查与后台下载保持开启，相关单测通过
macOS: shared code only；Linux/macOS 的自动更新入口未启用，本机未运行
Linux: shared code only；本次首个发布版只验证 Windows
```

## 更新源

本项目（`yzhou4390-cell/Hasteclip_CH_Optimize`）的更新源固定为：

```text
https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize/releases/latest/download/
```

Windows 应用通过 Velopack 的 `HttpSource` 读取：

- `releases.win.json`
- `HasteClip-<版本>-full.nupkg`
- `HasteClip-<版本>-delta.nupkg`（如有）

项目中的 `.github/workflows/release.yml` 会把 `Releases/*` 上传到 GitHub Release；首个版本 `v1.0.8` 由本地 Windows 发布脚本构建后上传。

## 设置与行为

- 设置里已经移除了“在线更新服务器地址”和“启动时自动检查更新”两个控件，也移除了原来的“已是最新版本”状态面板。
- 更新现在始终自动检查；启动后先检查一次，此后按内置间隔继续检查。
- 后台下载完成后，顶部会出现 “Update ready”；退出程序时自动安装，也可以点击按钮立即重启安装。
- 旧设置文件里的更新服务器地址（包括 `8.148.78.12`）在加载时会被重写为本项目 GitHub Releases 地址，自动检查被强制打开。
- 普通本地构建、GitHub Actions 构建都默认使用本项目；`HASTECLIP_UPDATE_REPO` 和 GitHub Actions 的 `GITHUB_REPOSITORY` 可以在其他 fork 中覆盖仓库。

相关代码位置：

- `crates/app/src/update.rs`：更新源、下载、安装
- `crates/app/src/settings.rs`：旧设置迁移和默认值
- `crates/app/src/main.rs`：启动更新线程
- `crates/app/src/settings_ui.rs`：移除更新设置界面，保留二次开发声明

## 发布新版本

- 版本必须高于当前已安装版本，Velopack 才会下载更新。
- 在 GitHub Actions 的 **Release** 工作流中发布时，语义化版本由提交记录/tag 决定；`.releaserc.json` 会把 `Releases/*` 上传到 GitHub Release。
- 需要再次手工构建 Windows 包时：

  ```powershell
  pwsh scripts/release.ps1 -Version 1.0.8
  ```

  然后把 `Releases/` 中的资源上传到对应 tag 的 Release。

## 限制

- 仓库必须是公开仓库，更新器不会携带 GitHub 令牌。
- 必须能访问 `github.com` 的 Release 资源域名。无法访问时，自动更新会失败，需要代理或镜像。
- 首个发布版只提供并验证 Windows 构建；macOS/Linux 包未验证，且本修改版的 macOS/Linux 自动更新线程尚未启用。
- GitHub 单个 Release 资源上限为 2 GB；当前全量更新包约 107–112 MB。
