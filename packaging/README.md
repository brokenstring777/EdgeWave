# EdgeWave 分发清单模板与校验（Scoop / WinGet）

本目录仅存放面向外部包管理仓库（**Scoop bucket** 与 **`microsoft/winget-pkgs`**）的清单模板。EdgeWave 本体保持 100% 本地离线、零额外运行时依赖、不含任何内置联网更新器；Scoop 清单中的 `checkver` / `autoupdate` 仅是外部 bucket 维护仓库的元信息字段，不随客户端执行。

> **权威产物原则**：所有对外清单必须严格绑定 **GitHub Release Build CI（windows-latest MSVC）** 产出的 `EdgeWave-v<version>-windows-x64.zip` 下载地址与 `SHA256SUMS.txt` 中的 ZIP SHA-256，禁止混用本地 GNU 构建产物或未验证哈希。
>
> **当前最新权威校验和示例（v1.4.0，Release Build run `51595177337` / job `159469997155`）**：ZIP `EdgeWave-v1.4.0-windows-x64.zip` 1,175,725 B、SHA-256 `114dee7570bcc0a97fadd352342fef0b2f02b354c7743f32f3e5ef84b6424d64`；包内 `EdgeWave-v1.4.0-windows-x64/EdgeWave.exe` 2,896,384 B、SHA-256 `4e912741cbab09919543bdfaff81c531657d669edc9e5e50f6e7c529556afa33`；`SHA256SUMS.txt` 205 B、SHA-256 `e57cfd7086e1717eca77cd627c35e9bc2e5382db1acd8b63ffc7620b06c52532`。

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
  -Version 1.4.0 `
  -ReleaseDate 2026-12-24 `
  -SumsFile <path-to-SHA256SUMS.txt> `
  -ZipPath <path-to-EdgeWave-v1.4.0-windows-x64.zip> `
  -RunWingetValidate

# 输出可提交的清单文件到 dist/manifests/（dist/ 已在 .gitignore 中）
pwsh -File .\scripts\validate-manifests.ps1 `
  -Version 1.4.0 `
  -ReleaseDate 2026-12-24 `
  -SumsFile <path-to-SHA256SUMS.txt> `
  -OutDir .\dist\manifests `
  -RunWingetValidate
```

3. 提交外部仓库：
   - **Scoop**：将输出目录中 `scoop/edgewave.json` 复制到目标 bucket 的 `bucket/edgewave.json`，提交前确认 `hash` 为小写 64 位十六进制且与权威 `SHA256SUMS.txt` 的 ZIP 行一致。
   - **WinGet (`microsoft/winget-pkgs`)**：将输出目录中 `winget/*.yaml` 复制到 `manifests/b/brokenstring777/EdgeWave/<version>/`，确保 `winget validate --manifest <dir>` 零错误后再发起 PR。

---

# EdgeWave Distribution Manifest Templates (Scoop / WinGet)

This directory contains manifest templates for external package repositories (**Scoop buckets** and **`microsoft/winget-pkgs`**). EdgeWave itself remains strictly offline with no extra runtime dependencies and no built-in auto-updater; Scoop's `checkver` / `autoupdate` fields are external bucket-maintainer metadata only.

All published manifests must bind strictly to the authoritative **GitHub Release Build CI (windows-latest MSVC)** `EdgeWave-v<version>-windows-x64.zip` URL and SHA-256 from `SHA256SUMS.txt`. Run `scripts/validate-manifests.ps1` with `-SumsFile` (and optionally `-ZipPath` and `-RunWingetValidate`) to render and verify every field before opening a PR.
