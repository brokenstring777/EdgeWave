# 安全政策（Security Policy）

本文档说明 EdgeWave 的受支持版本、漏洞报告方式、安全与隐私架构，以及当前二进制签名状态。英文版本见下方 [Security Policy (English)](#security-policy-english)。

## 支持的版本（Supported Versions）

| 版本 | 是否受维护 |
| :--- | :--- |
| `1.8.x` | ✅ 受维护：接收安全修复与缺陷修复 |
| `< 1.8` | ❌ 不再维护：不回溯移植安全修复 |

当前公开版本为 `v1.8.0`。安全更新只面向最新的 `1.8.x` 补丁版本提供，旧版本不追溯维护。

## 报告漏洞（Reporting a Vulnerability）

- **请勿在公开 Issue 中披露漏洞细节、PoC 或利用步骤。**
- 请通过本仓库的 GitHub **Security Advisories / Private vulnerability reporting** 私下提交：`https://github.com/brokenstring777/EdgeWave/security/advisories/new`（仓库 **Security** 标签页 → **Report a vulnerability**）。
- 本项目不公开个人邮箱，请只使用上述 GitHub 私下渠道。
- **响应预期**：维护者会尽力在 **5 个工作日内**确认收到；修复或缓解方案的时间取决于严重程度、复现难度与维护者可用性，不承诺固定修复时限。
- **信息披露礼仪**：在修复发布或双方商定披露时间之前，请保持细节私下沟通，不要提前公开利用代码或未修复细节；修复发布后，我们可在 Advisory 中致谢（如果你愿意）。

## 安全与隐私架构（Security & Privacy Architecture）

- **默认本地离线、零遥测**：零遥测、零统计上报，默认开箱不产生任何后台网络请求（`updates.auto_check = false`）。仅在用户手动点击「检查更新」或显式开启可选自动检查（每 24 小时）时，通过 Windows 原生 WinHTTP 向 GitHub 官方 Releases 的 4 个白名单域名发起只读 HTTPS 请求；下载包与解压后 `EdgeWave.exe` 均经纯 Rust FIPS 180-4 SHA-256 双重校验，绝不执行未校验文件。所有配置、图标缓存、日志、备份与更新时间戳仅保存在本机。
- **无全局输入钩子**：贴边唤醒采用约 30 Hz 的 `GetCursorPos` 轮询，不使用 `WH_MOUSE_LL` 或任何键盘钩子，不替换 `explorer.exe`。
- **日志默认脱敏**：日志默认对用户路径脱敏，并按单文件 `1 MiB` 自动轮转；诊断日志需显式开启（`diagnostic_logging = true` 或环境变量 `EDGEWAVE_DIAGNOSTIC=1`）。
- **配置备份默认排除最近启动记录**：版本化配置备份导出默认不包含 `recent_launches`；本地最近启动记录只保存规范化目标路径的 FNV-1a 64-bit 哈希、启动次数与时间戳，绝不落盘原始路径或应用名称。
- **屏幕采样仅在内存**：折射背景采样只在 `crystal` / `balanced` 档按需抓取触发侧区域，仅驻留内存，面板隐藏即释放，不写盘、不上传；`minimal` 档零折射抓屏。
- 更完整的隐私说明见 [README.md](./README.md) 的「隐私与数据」一节。

## 二进制真实性与代码签名（Binary Authenticity & Code Signing）

- 当前 `v1.8.0` 发布包为**未签名构建（NotSigned）**：包内 `EdgeWave.exe` 没有 Authenticode 代码签名，Windows SmartScreen 可能显示「未知发布者」。
- 请通过同一 Release 附件中的 `SHA256SUMS.txt` 核对 `.zip` 与解压后 `EdgeWave.exe` 的 SHA-256。分步校验方法、权威构建链路、可复现性边界与代码签名路线见 [`docs/RELEASE-VERIFICATION.md`](./docs/RELEASE-VERIFICATION.md)。
- 项目从未要求、也不会要求用户关闭 Microsoft Defender、SmartScreen 或其他系统安全功能；请仅在你能独立核验来源与完整性时自行决定是否运行。
- 项目计划在满足开源使用量与审核条件后申请 SignPath Foundation 免费开源代码签名，目前尚未获批；在获批并真正启用之前，不会宣称任何已签名状态。

---

# Security Policy (English)

This document covers supported versions, vulnerability reporting, the security and privacy architecture, and the current binary signing status of EdgeWave.

## Supported Versions

| Version | Maintained |
| :--- | :--- |
| `1.8.x` | ✅ Maintained: receives security and bug fixes |
| `< 1.8` | ❌ Unsupported: no backported security fixes |

The current public release is `v1.8.0`. Security updates are provided for the latest `1.8.x` patch release only; older versions are not maintained.

## Reporting a Vulnerability

- **Do not disclose vulnerability details, proof-of-concept code, or exploitation steps in public issues.**
- Report privately through this repository's GitHub **Security Advisories / Private vulnerability reporting**: `https://github.com/brokenstring777/EdgeWave/security/advisories/new` (repository **Security** tab → **Report a vulnerability**).
- This project does not publish a personal email address; please use the GitHub private channel above.
- **Response expectations**: the maintainer aims to acknowledge receipt within **5 business days**. Fix or mitigation timelines depend on severity, reproducibility, and maintainer availability; no fixed remediation deadline is promised.
- **Disclosure etiquette**: please keep details private until a fix is released or a disclosure date is agreed. Do not publish exploit code or unfixed details early. After a fix ships, we are happy to credit you in the advisory if you wish.

## Security & Privacy Architecture

- **Local-first by default, zero telemetry**: zero telemetry, zero analytics, and zero background network requests out of the box (`updates.auto_check = false`). Read-only HTTPS requests to four allowlisted official GitHub Releases hosts occur via native Windows WinHTTP only when the user manually clicks "Check for Updates" or explicitly opts into the 24-hour check; both the archive and extracted `EdgeWave.exe` are verified against `SHA256SUMS.txt` using pure-Rust FIPS 180-4 SHA-256 before any replacement. Configuration, icon cache, logs, backups, and update timestamps stay on your machine.
- **No global input hooks**: edge activation polls `GetCursorPos` at about 30 Hz; it never uses `WH_MOUSE_LL` or any keyboard hook and never replaces `explorer.exe`.
- **Logs redacted by default**: user paths are redacted by default, and logs rotate automatically at `1 MiB` per file; diagnostic logging is opt-in (`diagnostic_logging = true` or the `EDGEWAVE_DIAGNOSTIC=1` environment variable).
- **Recent-launch records excluded from backup export by default**: versioned configuration backup export excludes `recent_launches` by default; local recent-launch records store only FNV-1a 64-bit hashes of normalized target paths, launch counts, and timestamps — never raw paths or app names.
- **Screen sampling stays in memory**: refraction backdrop capture happens only in `crystal` / `balanced` modes on demand, stays in memory only, and is released as soon as the panel hides — never written to disk or transmitted; `minimal` performs zero refraction capture.
- See the "Privacy and Data" section of [README.en.md](./README.en.md) for the full privacy statement.

## Binary Authenticity & Code Signing

- The current `v1.8.0` release is an **unsigned build (NotSigned)**: `EdgeWave.exe` carries no Authenticode signature, so Windows SmartScreen may show an "Unknown publisher" warning.
- Verify the SHA-256 of the `.zip` and of the extracted `EdgeWave.exe` against `SHA256SUMS.txt` from the same Release. Step-by-step instructions, the authoritative build chain, the reproducibility boundary, and the code signing roadmap are in [`docs/RELEASE-VERIFICATION.md`](./docs/RELEASE-VERIFICATION.md).
- EdgeWave never asks users to disable Microsoft Defender, SmartScreen, or any other Windows security feature; only run the binary if you can independently verify its source and integrity.
- The project plans to apply for free open-source code signing from the SignPath Foundation once open-source usage and review criteria are met. This is not yet approved, and no signed status will be claimed before it is granted and actually enabled.
