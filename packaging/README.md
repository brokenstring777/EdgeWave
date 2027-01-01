# EdgeWave 分发清单模板与校验（Scoop / WinGet）

本目录存放面向外部包管理仓库（**`microsoft/winget-pkgs`** 与 **Scoop bucket**）的分发清单模板与校验工具。**`brokenstring777.EdgeWave` 已正式收录至官方 `microsoft/winget-pkgs`**（可直接运行 `winget install brokenstring777.EdgeWave` 安装、`winget upgrade brokenstring777.EdgeWave` 升级）。EdgeWave 本体保持零遥测、默认不产生后台网络请求（`v1.8.0` 起内置可选 WinHTTP 检查更新，默认关闭；且检测到 Scoop / WinGet / WindowsApps 托管目录时自动降级，绝不原地覆写以免破坏包管理器状态）；Scoop 清单中的 `checkver` / `autoupdate` 仅是外部 bucket 维护仓库的元信息字段，不随客户端执行。

> **权威产物原则**：所有对外清单必须严格绑定 **GitHub Release Build CI（windows-latest MSVC）** 产出的 `EdgeWave-v<version>-windows-x64.zip` 下载地址与 `SHA256SUMS.txt` 中的 ZIP SHA-256，禁止混用本地 GNU 构建产物或未验证哈希。
>
> **当前最新权威校验和示例（v1.8.1，Release Build run `53097877303` / job `164423875015`）**：ZIP `EdgeWave-v1.8.1-windows-x64.zip` 1,514,607 B、SHA-256 `e15ce739df7f224eaf70d1076a9a1c51075f85d7b5faf7014ac2a254b917fcf4`；包内 `EdgeWave-v1.8.1-windows-x64/EdgeWave.exe` 3,698,176 B、SHA-256 `143263669c0a3c4dd2a187aec772039da8f04306ef1135d37c52879bfaa498c8`；`SHA256SUMS.txt` 205 B、SHA-256 `0fad14c51d282478db83dbca21020c2f49c56712cb2760e66d0ee2279bc244dd`。

## 目录结构

| 路径 | 用途 |
| :--- | :--- |
| `packaging/scoop/edgewave.json.template` | Scoop 便携包清单模板（`extract_dir` 指向 `EdgeWave-v<version>-windows-x64`，`bin` 为 `EdgeWave.exe`，含 `SHA256SUMS.txt` 校验规则） |
| `packaging/winget/brokenstring777.EdgeWave.yaml.template` | WinGet version 清单模板（`ManifestVersion: 1.9.0`） |
| `packaging/winget/brokenstring777.EdgeWave.installer.yaml.template` | WinGet installer 清单模板（`zip` + `nested portable`，`PortableCommandAlias: edgewave`） |
| `packaging/winget/brokenstring777.EdgeWave.locale.en-US.yaml.template` | WinGet 默认英文 locale 清单模板 |
| `packaging/winget/brokenstring777.EdgeWave.locale.zh-CN.yaml.template` | WinGet 简体中文 locale 清单模板 |
| `scripts/validate-manifests.ps1` | 渲染模板并执行 JSON/YAML、URL、SHA-256、`SHA256SUMS.txt`、ZIP 结构与路径脱敏校验，可选调用 `winget validate` |

## 发版联动使用方式

1. 从 GitHub Release Build CI（`Release Build` workflow）或已发布 Release 下载权威 `EdgeWave-v<version>-windows-x64.zip` 与 `SHA256SUMS.txt` 到全新临时目录。
2. 运行渲染与校验脚本（默认仅渲染到临时目录并自动清理；传入 `-OutDir` 可输出供提交 PR 的最终清单）：

```powershell
# 校验已发布版本（示例：用 CI SHA256SUMS.txt + ZIP 双重核验并调用 winget validate）
pwsh -File .\scripts\validate-manifests.ps1 `
  -Version 1.8.1 `
  -ReleaseDate 2027-01-01 `
  -SumsFile <path-to-SHA256SUMS.txt> `
  -ZipPath <path-to-EdgeWave-v1.8.1-windows-x64.zip> `
  -RunWingetValidate

# 输出可提交的清单文件到 dist/manifests/（dist/ 已在 .gitignore 中）
pwsh -File .\scripts\validate-manifests.ps1 `
  -Version 1.8.1 `
  -ReleaseDate 2027-01-01 `
  -SumsFile <path-to-SHA256SUMS.txt> `
  -OutDir .\dist\manifests `
  -RunWingetValidate
```

3. 提交外部仓库：
   - **Scoop**：将输出目录中 `scoop/edgewave.json` 复制到目标 bucket 的 `bucket/edgewave.json`，提交前确认 `hash` 为小写 64 位十六进制且与权威 `SHA256SUMS.txt` 的 ZIP 行一致。
   - **WinGet (`microsoft/winget-pkgs`)**：将输出目录中 `winget/*.yaml` 复制到 `manifests/b/brokenstring777/EdgeWave/<version>/`，确保 `winget validate --manifest <dir>` 零错误后再发起 PR。

---

# EdgeWave Distribution Manifest Templates (Scoop / WinGet)

This directory contains manifest templates and validation tooling for external package repositories (**`microsoft/winget-pkgs`** and **Scoop buckets**). **`brokenstring777.EdgeWave` is officially published in `microsoft/winget-pkgs`** (`winget install brokenstring777.EdgeWave` / `winget upgrade brokenstring777.EdgeWave`). EdgeWave itself remains zero-telemetry with zero background network requests by default (starting in `v1.8.0`, an opt-in native WinHTTP update checker is available and automatically falls back without in-place overwrite inside Scoop / WinGet / WindowsApps folders); Scoop's `checkver` / `autoupdate` fields are external bucket-maintainer metadata only.

All published manifests must bind strictly to the authoritative **GitHub Release Build CI (windows-latest MSVC)** `EdgeWave-v<version>-windows-x64.zip` URL and SHA-256 from `SHA256SUMS.txt`. Run `scripts/validate-manifests.ps1` with `-SumsFile` (and optionally `-ZipPath` and `-RunWingetValidate`) to render and verify every field before opening a PR.
