# Rust 编译加速方案基准测试报告

- 测试日期：2026-12-24
- 测试机：Windows 11（10.0.26300）、8 逻辑核；rustc 1.100.1（stable-x86_64-pc-windows-msvc）、MSVC 14.44、Windows SDK 10.0.26100；crates 走 rsproxy 镜像
- 被测工程：`D:\Programming\Project\Rust\RustBuildBench`（依赖：clap derive、serde/serde_json、regex、rayon、chrono、anyhow，共 50 个 crate）
- 自动化脚本：`bench.ps1`；原始数据：`results\results.csv`（51 行）；每场景日志：`results\logs\`

## 1. 测试方法

- **工作负载**：`src\main.rs` 同时用到了所有依赖（clap 参数解析、rayon 并行迭代、regex 匹配、chrono 时间、serde/serde_json 序列化），避免依赖被优化掉；接近一个真实的中小型命令行/数据处理程序。
- **clean 构建**：每个场景先 `cargo clean`，再计时 `cargo build`，包含 cargo 启动、下载已缓存的依赖元数据、编译全部 50 个 crate 和链接。
- **增量重建**：clean 构建后往 `src\main.rs` 末尾追加一行注释，再计时 `cargo build`，模拟“改一行代码”。
- **切换方式**（不改项目文件）：
  - debug 信息：`CARGO_PROFILE_DEV_DEBUG=full | line-tables-only | 0`
  - 链接器：`RUSTFLAGS=-C linker=rust-lld.exe`（工具链自带）对比默认 `link.exe`
  - sccache：`RUSTC_WRAPPER=sccache.exe`、`SCCACHE_DIR=D:\Programming\CacheEnvironment\Rust\sccache\cache`、`CARGO_INCREMENTAL=0`；每次“冷缓存”前停掉 sccache 服务并清空缓存目录
- **轮次**：3 轮，偶数轮按倒序执行，抵消顺序和预热影响；下表取各场景 3 轮的中位数（sccache 热缓存有 warm-1/warm-2 两次独立测量，各取 3 轮中位数）。

运行方式：

```powershell
# Windows PowerShell 5.1（本机）
powershell -ExecutionPolicy Bypass -File D:\Programming\Project\Rust\RustBuildBench\bench.ps1 -Rounds 3
# 如果装了 PowerShell 7，也可以直接：pwsh .\bench.ps1 -Rounds 3
# 只测链接器/debug/check，不测 sccache：加 -SkipSccache
```

## 2. 结果

### 2.1 链接器 × debug 信息级别（单位：秒，中位数）

| 场景 | debug | 链接器 | clean 构建 | 改一行后重建 | clean 相对基线 |
| --- | --- | --- | ---: | ---: | ---: |
| link_full（基线） | full | link.exe | 5.35 | 0.51 | 1.00× |
| lld_full | full | rust-lld.exe | 5.32 | 0.53 | 0.99× |
| link_lines | line-tables-only | link.exe | 5.03 | 0.48 | 0.94× |
| lld_lines | line-tables-only | rust-lld.exe | 5.07 | 0.45 | 0.95× |
| link_none | 0 | link.exe | 4.99 | 0.45 | 0.93× |
| lld_none | 0 | rust-lld.exe | 4.87 | 0.39 | 0.91× |

原始值（clean）：link_full 5.26/5.35/5.44；lld_full 5.26/5.32/5.38；link_lines 4.99/5.03/5.06；lld_lines 4.94/5.07/5.11；link_none 4.99/4.99/5.09；lld_none 4.80/4.87/5.01。

调试信息产物体积（同一工程实测）：`debug = full` 时 PDB 31.4 MB、exe 5.12 MB；`line-tables-only` 时 PDB 15.8 MB、exe 4.47 MB；`debug = 0` 时 PDB 5.5 MB、exe 4.47 MB。

### 2.2 cargo check 与 sccache（单位：秒，中位数）

| 场景 | 配置 | clean / 首次 | 改一行后重建 | 相对同配置无缓存 |
| --- | --- | ---: | ---: | ---: |
| cargo check | 默认 full，只做类型检查 | 4.15 | — | 比 baseline 快约 22% |
| sccache 冷缓存 | rust-lld + line-tables-only，清空缓存后首次构建 | 5.77 | — | 比 lld_lines 的 5.07 慢约 14% |
| sccache 热缓存 | 同上，清空 target 后重建（依赖全部命中） | 2.11 | 0.43 | 比 lld_lines 的 5.07 快约 58%（约 2.4×） |

- sccache 热缓存两次独立测量中位数分别为 2.11 s（warm-1）和 2.14 s（warm-2）；“改一行后重建”0.43 s 是开启 sccache 且 `CARGO_INCREMENTAL=0` 时测的，与普通增量重建（0.45–0.51 s）基本持平。
- sccache 版本 0.23.0（官方 Windows x86_64 预编译包，SHA-256 校验通过），放在 `D:\Programming\CacheEnvironment\Rust\sccache\bin\sccache.exe`。

## 3. 结论

1. **收益最大的是 sccache 热缓存**：clean 重建从 5.07 s 降到 2.11 s（约 2.4 倍），代价是首次构建略慢（5.77 s）并占用 D 盘缓存空间；对“经常 cargo clean / 切分支 / 多项目共用依赖”的场景最有用。日常只改一行代码时，本来就只有 0.4–0.5 s，sccache 不会拖慢（0.43 s）。
2. **debug 级别**：`full → line-tables-only` 让 clean 构建快约 6%（5.35 → 5.03 s），PDB 从 31.4 MB 降到 15.8 MB，断点仍可用（局部变量信息减少），性价比高；再降到 `0` 只再多省 0.04–0.2 s，但完全没有调试信息，更适合 CI 或确定不调试时用。
3. **rust-lld 在这个规模下没有可测量的优势**：与 link.exe 的差异只有 ±0.15 s 以内（link_full 5.35 vs lld_full 5.32；link_lines 5.03 vs lld_lines 5.07），属于噪声范围。这个 50 crate、5 秒级的工程链接阶段占比太小。大二进制 / 链接重的项目可以再单独试，但不作为默认推荐。
4. **`cargo check`**：clean 状态下 4.15 s，比完整 build 的 5.35 s 快约 22%；它的价值主要在更大的代码库里（跳过代码生成/链接），改代码后的类型检查循环仍建议常用。
5. 增量重建（不换编译器缓存）在 6 种配置下都只要 0.39–0.53 s，说明这个工程本身就是“快”的；要再快只能靠缓存整段 clean 构建。

> 说明：Cranelift 后端、nightly 并行前端等实验特性未纳入测试（需要 nightly、不属于稳定方案）；测试结果仅代表这台 8 核机器和这个 50 crate 的工程。

## 4. 推荐方案

按实测数据，**最佳默认组合 = sccache + `debug = "line-tables-only"`，链接器保持默认 link.exe**：

1. 用户级环境变量（全局生效，所有 Cargo 项目共用）：
   ```powershell
   [Environment]::SetEnvironmentVariable('RUSTC_WRAPPER', 'D:\Programming\CacheEnvironment\Rust\sccache\bin\sccache.exe', 'User')
   [Environment]::SetEnvironmentVariable('SCCACHE_DIR', 'D:\Programming\CacheEnvironment\Rust\sccache\cache', 'User')
   [Environment]::SetEnvironmentVariable('CARGO_INCREMENTAL', '0', 'User')
   ```
2. 每个项目的 `Cargo.toml` 里加（而不是设全局环境变量，方便单个项目按需改回 full）：
   ```toml
   [profile.dev]
   debug = "line-tables-only"
   ```
   纯 CI 或不需要调试时可以用 `debug = 0`。
3. 链接器不折腾，保持默认 `link.exe`；只有当你发现某个大工程链接耗时占大头时，再临时用 `RUSTFLAGS=-C linker=rust-lld.exe` 对照测一下。
4. 写代码过程中用 `cargo check` / `cargo clippy`，运行前再 `cargo build` / `cargo run`。

预期效果（本基准工程）：clean 构建 5.35 s → 约 2.1 s（≈2.5×），改一行后重建约 0.43 s，PDB 体积减半；代价是首次构建多约 0.7 s、sccache 缓存在 `D:\Programming\CacheEnvironment\Rust\sccache\cache` 持续增长（可随时清空）。

注意：`sccache` 缓存的是各依赖 crate 的编译结果，修改自身源码后的那次构建仍要重新编译当前 crate；`CARGO_INCREMENTAL=0` 是 sccache 官方建议，能让缓存命中更稳定。
