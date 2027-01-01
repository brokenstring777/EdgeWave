# 发布校验与代码签名透明度说明（Release Verification）

本文档公开记录 EdgeWave 正式发布包的权威构建链路、完整性校验方法、可复现性边界，以及代码签名现状与路线。中文在前，英文版本见下方 [Release Verification & Code Signing Transparency (English)](#release-verification--code-signing-transparency-english)。

## 1. 权威构建链路（Authoritative Build Chain）

- **工作流文件**：[`.github/workflows/release-build.yml`](../.github/workflows/release-build.yml)（工作流名 `Release Build`）
- **触发条件**：推送 `v*` 标签（正式发布走此路径）或手动 `workflow_dispatch`
- **运行环境**：GitHub Actions 托管运行器 `windows-latest`（x64，MSVC 工具链）
- **作业**：job id `build-artifact`，显示名 `Build Windows x64 artifact`
- **权限**：`contents: read`（只读仓库内容）
- **步骤**：
  1. `Checkout` — `actions/checkout@v7`
  2. `Build and verify local package` — 在 PowerShell 7（`shell: pwsh`）中运行 `./scripts/build-release.ps1 -Version <标签去掉前缀 v>`（标签触发时）或 `./scripts/build-release.ps1`（手动触发时）。打包脚本以 `Cargo.toml` 的 `package.version` 为唯一版本来源，使用 `cargo build --release --locked` 构建，按运行环境动态生成并注入 `--remap-path-prefix` 路径脱敏参数；随后校验 staged exe 的 PE VersionInfo（`FileVersion` / `ProductVersion`）、图标与已知构建根路径，全部通过后才生成 `dist/*.zip` 与 `dist/SHA256SUMS.txt`。
  3. `Upload zip and checksum` — `actions/upload-artifact@v7` 上传 `dist/*.zip` 与 `dist/SHA256SUMS.txt`，制品名 `EdgeWave-windows-x64`。

所有正式 Release 压缩包均由该工作流在 GitHub Actions 的 `windows-latest` 运行器上，从本仓库公开源码与 `--locked` 锁定的依赖构建，并附带 `SHA256SUMS.txt`。`SHA256SUMS.txt` 由打包脚本在全部校验通过后生成，包含两行：zip 包与包内 `EdgeWave.exe` 的小写 SHA-256（`<hash>  <相对路径>` 格式）。

> 已发布示例：`v1.8.1` 的 Windows x64 正式包来自 Release Build CI（run `53097877303`，job `164423875015`），与 [README.md](../README.md)「实测性能」引用的权威产物一致。

## 2. 分步校验指南（Step-by-Step Verification）

以下以 `v1.8.1` 为例；其它版本把文件名中的版本号替换为对应发布号即可。请始终使用**同一 Release 附件**中的 `SHA256SUMS.txt`。

**前置**：把 `EdgeWave-v1.8.1-windows-x64.zip` 与 `SHA256SUMS.txt` 下载到同一目录，并在该目录执行：

```powershell
Expand-Archive -Path .\EdgeWave-v1.8.1-windows-x64.zip -DestinationPath . -Force
```

解压后会得到一层顶层目录 `EdgeWave-v1.8.1-windows-x64\`，其中包含 `EdgeWave.exe`（若用其它工具解压，请按实际路径调整下方命令）。

### 2.1 使用 `certutil`（CMD 或 PowerShell）

```bat
certutil -hashfile .\EdgeWave-v1.8.1-windows-x64.zip SHA256
certutil -hashfile .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe SHA256
type .\SHA256SUMS.txt
```

### 2.2 使用 PowerShell `Get-FileHash`

```powershell
Get-FileHash .\EdgeWave-v1.8.1-windows-x64.zip -Algorithm SHA256
Get-FileHash .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

`SHA256SUMS.txt` 的两行结构如下（`<...>` 代表对应哈希）：

```text
<hash-of-zip>  EdgeWave-v1.8.1-windows-x64.zip
<hash-of-exe>  EdgeWave-v1.8.1-windows-x64/EdgeWave.exe
```

两条实际哈希都应与 `SHA256SUMS.txt` 中对应行一致；任意一条不一致都不要运行该包，请重新下载并再次核对。

一行式复核（PowerShell，在解压目录的上一级运行，即能直接访问 `.\EdgeWave-v1.8.1-windows-x64.zip` 的目录）：

```powershell
$lines = Get-Content .\SHA256SUMS.txt
$zipLine = [string]($lines | Where-Object { $_ -like '*.zip' } | Select-Object -First 1)
$exeLine = [string]($lines | Where-Object { $_ -like '*EdgeWave.exe' } | Select-Object -First 1)
$zipExpected = ($zipLine -split '\s+')[0].ToLower()
$exeExpected = ($exeLine -split '\s+')[0].ToLower()
$zipActual = (Get-FileHash .\EdgeWave-v1.8.1-windows-x64.zip -Algorithm SHA256).Hash.ToLower()
$exeActual = (Get-FileHash .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe -Algorithm SHA256).Hash.ToLower()
"zip: $($zipActual -eq $zipExpected)"
"exe: $($exeActual -eq $exeExpected)"
```

两行结果均为 `True` 才表示 zip 与 exe 都与校验和文件一致。

### 2.3 查看 PE 属性页的 `FileVersion` / `ProductVersion`

在资源管理器右键 `EdgeWave.exe` → **属性** → **详细信息**，核对：

- **文件版本（FileVersion）**：`v1.8.1` 为 `1.8.1.0`
- **产品版本（ProductVersion）**：`v1.8.1` 为 `1.8.1`

PowerShell 等价写法：

```powershell
(Get-Item .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe).VersionInfo |
  Select-Object FileVersion, ProductVersion
```

版本属性由 `build.rs` 从 `CARGO_PKG_VERSION` 派生（数字段为 `主.次.修订.0`），唯一版本来源为 `Cargo.toml` 的 `package.version`。

## 3. 可复现性边界（Reproducibility Boundary）

- **路径脱敏打包 ≠ 逐字节可复现构建**：`scripts/build-release.ps1` 仅通过 `--locked` 固定 Cargo 依赖，并用 `--remap-path-prefix` 脱敏已知构建根；压缩前对 staged exe 做 VersionInfo、图标与**已知构建根路径扫描**（只筛查已知构建根，并非对所有可能路径的穷尽保证）。
- 当前未锁定 Rust 工具链版本，PE 时间戳与 zip 条目 mtime 不受控，`build.rs` 也存在资源编译器与内置纯 Rust COFF 两条产物路径，因此第三方重新构建**不保证**得到相同 SHA-256。
- `SHA256SUMS.txt` 用于核对下载/传输完整性与 Release 附件的一致性，**不是**可复现构建声明。
- 本节与 [README.md](../README.md) / [README.en.md](../README.en.md) 的「从源码构建 / Build from Source」保持同一口径。

## 4. 代码签名现状与路线（Code Signing Status & Policy）

### 4.1 当前状态

- **状态：`NotSigned`（未签名）**。`v1.8.1`（及 `v1.7.1` 等历史发布包）中的 `EdgeWave.exe` 未附带 Authenticode 签名；Windows SmartScreen 可能提示「未知发布者」。
- 本项目**不会**要求用户关闭 Defender、SmartScreen 或其他 Windows 安全功能；是否运行请以你独立的核验结果（来源、`SHA256SUMS.txt`、版本属性，或自行从源码构建）为准。
- 完整性与构建来源请按第 1–3 节核验。

### 4.2 路线：计划申请 SignPath Foundation

- EdgeWave 是 **MIT 许可的非营利个人开源工具**。项目计划在满足开源使用量与审核条件后，申请 **SignPath Foundation** 的免费开源代码签名；**目前尚未获批，也没有已确定的获批或签名上线时间。**
- 如未来获批并接入 SignPath，签名构建将遵循以下公开承诺：
  - 签名证书的发布者将显示为 **SignPath Foundation**（而不是 EdgeWave 或任何个人）；
  - 签名在 **CI 边界**执行（仅针对 Release 工作流产出的正式构建产物），不引入本地手工签名步骤；
  - 签名用于验证发布者身份、降低「未知发布者」障碍，**不保证** SmartScreen 立即不再提示（代码签名不等同于信誉豁免）；
  - 不会改变 EdgeWave 运行时的**零遥测、默认不产生后台网络请求**承诺（仅在手动或显式开启可选检查更新时访问 GitHub 官方 Releases）：签名属于发布与分发环节，应用运行行为保持不变。
- 在真正获批并启用签名之前，本页与 README 都将如实标注当前为未签名构建，不虚构任何签名承诺。

---

# Release Verification & Code Signing Transparency (English)

This document publicly records the authoritative build chain for official EdgeWave release packages, how to verify integrity and version properties, the reproducibility boundary, and the current code signing status and roadmap.

## 1. Authoritative Build Chain

- **Workflow file**: [`.github/workflows/release-build.yml`](../.github/workflows/release-build.yml) (workflow name `Release Build`)
- **Triggers**: push of `v*` tags (the path for official releases) or manual `workflow_dispatch`
- **Runner**: GitHub Actions hosted `windows-latest` (x64, MSVC toolchain)
- **Job**: job id `build-artifact`, display name `Build Windows x64 artifact`
- **Permissions**: `contents: read` (read-only repository content)
- **Steps**:
  1. `Checkout` — `actions/checkout@v7`
  2. `Build and verify local package` — runs `./scripts/build-release.ps1 -Version <tag without the leading v>` (tag trigger) or `./scripts/build-release.ps1` (manual trigger) under PowerShell 7 (`shell: pwsh`). The packaging script takes `package.version` from `Cargo.toml` as the single version source, builds with `cargo build --release --locked`, and dynamically generates `--remap-path-prefix` mappings from the environment. It then validates the staged executable's PE VersionInfo (`FileVersion` / `ProductVersion`), icon, and known build-root paths; only after every gate passes does it create `dist/*.zip` and `dist/SHA256SUMS.txt`.
  3. `Upload zip and checksum` — `actions/upload-artifact@v7` uploads `dist/*.zip` and `dist/SHA256SUMS.txt` under the artifact name `EdgeWave-windows-x64`.

All official Release zip packages are built by this workflow on GitHub Actions' `windows-latest` runner from the public source in this repository with `--locked` dependencies, and are accompanied by `SHA256SUMS.txt`. The packaging script writes `SHA256SUMS.txt` only after all checks pass; it contains two lines with lowercase SHA-256 digests of the zip and of the `EdgeWave.exe` inside it (`<hash>  <relative path>` format).

> Published example: the `v1.8.1` Windows x64 official package comes from Release Build CI (run `53097877303`, job `164423875015`), matching the authoritative artifact cited under "Measured Performance" in [README.en.md](../README.en.md).

## 2. Step-by-Step Verification

The examples below use `v1.8.1`; for other releases, replace the version in the file names with the matching release number. Always use the `SHA256SUMS.txt` from the **same Release**.

**Prerequisite**: download `EdgeWave-v1.8.1-windows-x64.zip` and `SHA256SUMS.txt` into the same folder, then run in that folder:

```powershell
Expand-Archive -Path .\EdgeWave-v1.8.1-windows-x64.zip -DestinationPath . -Force
```

Extraction produces one top-level folder `EdgeWave-v1.8.1-windows-x64\` containing `EdgeWave.exe` (adjust the commands below if you extracted with another tool).

### 2.1 Using `certutil` (CMD or PowerShell)

```bat
certutil -hashfile .\EdgeWave-v1.8.1-windows-x64.zip SHA256
certutil -hashfile .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe SHA256
type .\SHA256SUMS.txt
```

### 2.2 Using PowerShell `Get-FileHash`

```powershell
Get-FileHash .\EdgeWave-v1.8.1-windows-x64.zip -Algorithm SHA256
Get-FileHash .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

`SHA256SUMS.txt` has this two-line layout (`<...>` stands for the corresponding digest):

```text
<hash-of-zip>  EdgeWave-v1.8.1-windows-x64.zip
<hash-of-exe>  EdgeWave-v1.8.1-windows-x64/EdgeWave.exe
```

Both computed digests must match their lines in `SHA256SUMS.txt`. If either one differs, do not run the package; download it again and re-check.

One-shot check (PowerShell, run from the parent of the extracted folder — the folder that directly contains `.\EdgeWave-v1.8.1-windows-x64.zip`):

```powershell
$lines = Get-Content .\SHA256SUMS.txt
$zipLine = [string]($lines | Where-Object { $_ -like '*.zip' } | Select-Object -First 1)
$exeLine = [string]($lines | Where-Object { $_ -like '*EdgeWave.exe' } | Select-Object -First 1)
$zipExpected = ($zipLine -split '\s+')[0].ToLower()
$exeExpected = ($exeLine -split '\s+')[0].ToLower()
$zipActual = (Get-FileHash .\EdgeWave-v1.8.1-windows-x64.zip -Algorithm SHA256).Hash.ToLower()
$exeActual = (Get-FileHash .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe -Algorithm SHA256).Hash.ToLower()
"zip: $($zipActual -eq $zipExpected)"
"exe: $($exeActual -eq $exeExpected)"
```

Both lines must print `True` for the zip and the exe to match the checksum file.

### 2.3 Checking `FileVersion` / `ProductVersion` in PE properties

In Explorer, right-click `EdgeWave.exe` → **Properties** → **Details** and confirm:

- **File version (`FileVersion`)**: `1.8.1.0` for `v1.8.1`
- **Product version (`ProductVersion`)**: `1.8.1` for `v1.8.1`

PowerShell equivalent:

```powershell
(Get-Item .\EdgeWave-v1.8.1-windows-x64\EdgeWave.exe).VersionInfo |
  Select-Object FileVersion, ProductVersion
```

Version properties are derived by `build.rs` from `CARGO_PKG_VERSION` (numeric fields are `major.minor.patch.0`); the single version source is `package.version` in `Cargo.toml`.

## 3. Reproducibility Boundary

- **Path-scrubbed packaging is not a byte-for-byte reproducible build**: `scripts/build-release.ps1` pins Cargo dependencies only via `--locked` and scrubs known build roots with `--remap-path-prefix`. Before compression it validates the staged executable's VersionInfo and icon and runs a **known build-root path scan** (screening known build roots only, not an exhaustive guarantee against every possible path).
- The Rust toolchain version is not pinned, PE timestamps and zip entry mtimes are uncontrolled, and `build.rs` has two artifact paths (resource compiler vs. built-in pure-Rust COFF). A third-party rebuild is therefore **not guaranteed** to produce the same SHA-256.
- `SHA256SUMS.txt` is for verifying download/transfer integrity and consistency with the Release assets; it is **not** a reproducible-build claim.
- This section uses the same scope as "Build from Source" in [README.md](../README.md) / [README.en.md](../README.en.md).

## 4. Code Signing Status & Policy

### 4.1 Current Status

- **Status: `NotSigned`.** `EdgeWave.exe` in `v1.8.1` (and earlier releases such as `v1.7.1`) carries no Authenticode signature; Windows SmartScreen may show an "Unknown publisher" warning.
- This project **does not** ask users to disable Defender, SmartScreen, or any other Windows security feature. Whether to run the binary is your own decision based on independent verification (source, `SHA256SUMS.txt`, version properties, or building from source yourself).
- For integrity and build provenance, follow sections 1–3 above.

### 4.2 Roadmap: Planned Application to the SignPath Foundation

- EdgeWave is a **non-profit, personal open-source tool under the MIT License**. The project plans to apply for free open-source code signing from the **SignPath Foundation** once open-source usage and review criteria are met; **no approval has been granted yet, and no approval or signing date is fixed.**
- If SignPath is approved and integrated in the future, signed builds will follow these public commitments:
  - The signing certificate publisher will be shown as **SignPath Foundation** (not EdgeWave or any individual);
  - Signing will happen at the **CI boundary** (only on official build artifacts produced by the Release workflow), with no local manual signing step;
  - Signing verifies publisher identity and reduces the "Unknown publisher" hurdle; it **does not guarantee** that SmartScreen stops warning immediately (code signing is not a reputation exemption);
  - It will not change EdgeWave's runtime commitments to **zero telemetry and zero background network requests by default** (contacting official GitHub Releases only on manual check or opt-in auto-check): signing belongs to the release and distribution stage; runtime behavior stays the same.
- Until signing is actually granted and enabled, this page and the README will state plainly that the current build is unsigned, and no signing promise will be fabricated.
