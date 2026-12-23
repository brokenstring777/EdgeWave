<div align="center">

<img src="assets/edgewave.ico" width="76" alt="EdgeWave Logo" />

# EdgeWave

**把桌面还给壁纸，把应用放在指尖。**

Windows 11 · 小体积纯 Rust 原生边缘启动器 · 零 WebView2 / Electron

<img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4?style=flat-square" alt="Platform: Windows 11 x64" /> <img src="https://img.shields.io/badge/Built%20with-Rust-B7410E?style=flat-square" alt="Built with: Rust" /> <img src="https://img.shields.io/badge/Size-2.36%20MiB-0F766E?style=flat-square" alt="Size: 2.36 MiB" /> <img src="https://img.shields.io/badge/Release-v1.2.1-1E40AF?style=flat-square" alt="Release: v1.2.1" /> <img src="https://img.shields.io/badge/License-MIT-475569?style=flat-square" alt="License: MIT" />

<br />

简体中文 · [English](./README.en.md) | [下载体验](#快速开始) · [实测性能](#实测性能) · [隐私说明](#隐私与数据) · [源码构建](#从源码构建) · [更新日志](./CHANGELOG.md)

</div>

---

<div align="center">

<img src="docs/screenshots/preview-blue.jpg" width="92%" alt="EdgeWave 蓝夜雨景：首页常用、弹出文件夹与极简搜索入口" />

<sub>蓝夜雨景 · 首页 <code>★ 常用</code>、弹出文件夹与极简搜索入口</sub>

<br />
<br />

<img src="docs/screenshots/preview-red.jpg" width="92%" alt="EdgeWave 红夜雨景：字母轨波浪滑选与青音液态玻璃 2.0 真实折射" />

<sub>红夜雨景 · 字母轨波浪滑选与青音液态玻璃 2.0 真实折射</sub>

</div>

---

## 核心特性

| 特性 | 体验亮点 |
| :--- | :--- |
| **贴边波浪滑选** | 鼠标轻触屏幕左/右边缘即无框羽化展开，采用双层无框羽化穿透，不遮挡右上角窗口按钮、空桌面空白区与系统托盘点击；点击面板空白穿透区立即收起；沿 `★` / `A–Z` / `#` 字母轨滑动触发高斯波浪，支持英文与汉字拼音首字母；主列表滚动时显示 2 秒极细滚动指示条，位于远离字母轨一侧的内缘（左面板在右缘、右面板在左缘），复用停帧一次性定时器，与点击穿透判定解耦。 |
| **弹出文件夹** | 默认集成下载、文档、图片（自动兼容 OneDrive 重定向），悬停即展开预览并带斜向移出防误收锁定；弹出文件夹可滚动浏览：历史默认 `max_items = 15`（及 `0`）自动放宽至 80 项、硬上限 200 项，预解码前 20 项图标，支持独立滚轮路由（不穿透主列表）、键盘跟随滚动、顶部/底部柔和渐隐与极细滚动指示条；支持面板内顶部玻璃胶囊原生重命名与排序切换（按修改时间 / 按名称）；已展开的文件夹行再次左键即折叠关闭（右上角「打开文件夹」与右键仍可打开目录）。 |
| **顶部胶囊光标编辑与中文 IME** | 顶部玻璃胶囊重命名、输入与新建应用分组均支持原生单行光标编辑：`←` / `→`、`Home` / `End`、点击文字定位光标、`Delete`、`Ctrl+Backspace`、`Ctrl+A/C/X/V`，超长文本横向滚动并裁切；中文输入法组合窗与候选窗跟随光标，全选后可直接输入中文覆盖。 |
| **虚拟应用分组与置顶 / 置底** | `app_group` 虚拟应用分组原生闭环：面板空白处、文件夹或应用行（含 UWP）右键可新建分组、一键加入/移出（最多展示 6 个分组，超过 6 个时优先展示已加入分组并保留原下标）或「新建分组并加入...」；新建时复用顶部玻璃胶囊单行编辑器与 IME，重名会被拒绝。虚拟分组内隐藏「移至回收站」并提供「从当前分组移除」；分组增删改原位轻量保存，不重扫全盘。收藏与文件夹右键均支持「置顶 / 置底」快速排序。 |
| **分组快速勾选组建模式** | 新建虚拟分组后**自动进入**该分组的快速勾选模式：顶部胶囊支持拼音 / 多词空格分词实时筛选，**已加入项恒置顶**（组内稳定顺序），连续勾选即原位轻量保存（不重扫全盘），退出时给出完成汇总 Toast（「已更新分组（N 项）」）。弹出层右上角「管理」与分组右键「管理成员...」两条入口均可进入该模式。 |
| **可选滑动字母气泡** | 沿字母轨滑动时可显示当前字母气泡（`appearance.rail_scrub_bubble`，**默认关闭**）：右侧面板紧凑贴合不压文字，左侧为独立走廊不压图标；轻量化磨砂圆底、平滑跟随与缩放弹出，激活时压暗轨道内对应激活字母，避免重复显示同字母视觉。 |
| **玻璃轻量 Toast** | 操作反馈以列表底部的玻璃轻量 Toast 呈现：`FadeIn → Holding（停帧）→ FadeOut`，保持期仅靠一次性定时器唤醒淡出，不空转帧循环；Toast 与 `edge_watcher` 穿透判定解耦，不阻挡面板点击与自动收起，消失后自动回收窗口绘制区域；内置双语高频操作反馈（复制路径、隐藏、排序、固定/移除常用、文件夹重命名、切换应用模式、刷新、分组增删与置顶/置底等）。 |
| **键鼠两栖搜索** | 点击展开面板右上角放大镜图标，或启用并按下全局搜索热键（默认 `Alt+Z`，初始关闭），实时支持拼音首字母、多词空格分词匹配与本地隐私哈希最近启动加权；搜索结果右键不提前收起。 |
| **液态玻璃 2.0** | 原生 D3D11 / HLSL 光学折射与通透高光，提供三档视觉密度与柔和/晶莹/微光三档反光强度；`minimal` 档为「极简纯色」，零折射抓屏且永不触发 `D3DCompile`。 |
| **壁纸自适应与双语界面** | 按壁纸明暗自动切换浅/深色主题，可选跟随壁纸主题色与无暗幕「空桌面时钟与常用」（兼容静态/幻灯片/动态壁纸）；动态壁纸玻璃刷新默认关闭，显式开启后可选关闭 / 省电 1.5s / 标准 0.85s / 流畅 0.5s 四选一；主列表与弹出层滚动条配色统一随深 / 浅明暗与壁纸强调色平滑联动；内置中英双语界面（`language = "auto" \| "zh-CN" \| "en-US"`，默认跟随 Windows 系统界面语言，托盘可一键实时切换）。 |
| **多屏触发与去重管理** | 支持桌面模式与应用模式（桌面 + 开始菜单 + 可选 UWP）自动合并同名项；支持收藏固定排序、隐藏恢复与系统右键菜单，并提供多屏触发策略、触发灵敏度预设与前台应用「免打扰名单」；混合 DPI 多屏按显示器缩放归一化触发带宽度，适配左/右/顶异位任务栏（含 4K 200% 托盘区）。 |

---

## 视觉密度

开箱默认配置为 `glass_density = "crystal"`、`glass_reflection = "soft"`（柔和反光）、`follow_wallpaper_accent = false`、`live_backdrop_refresh = false`，均可在系统托盘「外观与玻璃」子菜单实时切换；动态壁纸玻璃刷新显式开启后可在托盘「动态壁纸玻璃刷新」中四选一：关闭 / 省电 `1.5s` / 标准 `0.85s` / 流畅 `0.5s`，对应 `appearance.live_backdrop_interval_ms`（默认 `850`，夹紧 `250~5000`，`0` 回退 `850`）。

| 档位 | 折射范围 | 折射抓屏 | 适用场景 |
| :--- | :--- | :---: | :--- |
| `crystal`（晶莹玻璃，默认） | 全部面板与行胶囊启用原生 D3D11 / HLSL 折射与高光 | 是（展开前抓取触发侧 620 DIP 宽 × 显示器全高，仅内存） | 追求完整液态玻璃质感、日常硬件加速 GPU 环境 |
| `balanced`（轻盈玻璃） | 字母轨、搜索胶囊、弹出文件夹与右键菜单保留折射；普通行常态极弱底座，悬停/按压/聚焦时显现折射胶囊 | 是（展开前抓取触发侧 620 DIP 宽 × 显示器全高，仅内存） | 兼顾光学层次与克制阅读体验 |
| `minimal`（极简纯色） | 关闭 D3D11 折射，仅保留羽化幕与精简的 D2D 半透明表面/悬停胶囊 | **否**（零抓屏，且永不触发 `D3DCompile`） | 偏好不抓折射背景、较低 GPU 负载或极简桌面风格 |

> 上表的「折射抓屏」仅指玻璃折射背景采样；在 `crystal` / `balanced` 档下，展开期间可见态也会按需刷新折射（受密度、`live_backdrop_refresh` 开关与 `live_backdrop_interval_ms` 节拍控制）。壁纸主题取色是独立路径，由主题设置控制且默认开启，详见[隐私与数据](#隐私与数据)。

---

## 快速开始

1. 从 [Releases 页面](https://github.com/brokenstring777/EdgeWave/releases) 下载 `EdgeWave-v1.2.1-windows-x64.zip`，解压至固定目录（例如 `D:\Apps\`）。
2. *(可选)* 核对下载完整性：从同一 Release 的附件（Assets）下载 `SHA256SUMS.txt`，与 zip 放在同一目录，运行 `certutil -hashfile .\EdgeWave-v1.2.1-windows-x64.zip SHA256`，将结果与 `SHA256SUMS.txt` 中同名 zip 行比对。
3. 压缩包内已含一层顶层目录，解压后的实际结构为：

   ```text
   EdgeWave-v1.2.1-windows-x64/
   ├── EdgeWave.exe
   ├── README.md
   ├── LICENSE
   └── THIRD-PARTY-NOTICES.txt
   ```

   双击运行 `D:\Apps\EdgeWave-v1.2.1-windows-x64\EdgeWave.exe`（按实际解压位置调整）。系统托盘会出现蓝色波浪徽章，首次展开显示一次简短欢迎引导；默认不开启开机自启、不占用全局快捷键。
4. 如需开机自启，右键托盘图标勾选「开机自动启动」。

> **包管理器清单模板**：仓库 `packaging/` 目录提供 Scoop 与 WinGet 1.9.0 清单模板，并配套 `scripts/validate-manifests.ps1` 校验脚本。EdgeWave 本体**不含任何内置联网更新器**，模板与对外清单强绑定 Release Build CI（MSVC）产出的 `SHA256SUMS.txt` 校验和，不采信本地构建产物哈希。
>
> **首次运行提示（未签名）**：当前构建未做 Authenticode 签名，Windows SmartScreen 可能提示「Windows 已保护你的电脑」。确认已从上方 Release 链接下载并核对 `SHA256SUMS.txt` 后，点击 **「更多信息」→「仍要运行」** 即可；详细说明见「未签名说明」。
>
> **系统要求**：Windows 11（x64，推荐开启硬件加速 GPU）。

---

## 操作速查

| 操作 | 行为 |
| :--- | :--- |
| 鼠标移至屏幕左/右触发边（默认左侧 2px） | 停靠约 100ms（可选悬停快速展开 0.06秒 / 悬停适中展开 0.10秒 / 悬停防误触展开 0.18秒）后平滑展开面板；支持全部外边缘或仅主显示器；混合 DPI 下按显示器缩放归一化触发带宽度，兼容左/右/顶异位任务栏 |
| 沿字母轨上下滑动 | 高斯波浪实时聚焦对应首字母分组与 `★ 常用`；启用「滑动字母显示气泡」后同步显示当前字母气泡（默认关闭） |
| 主列表滚动 | 极细滚动指示条在远离字母轨一侧的内缘显示（左面板在右缘、右面板在左缘），2 秒后自动淡出（不阻挡点击与自动收起） |
| 悬停文件夹项 | 约 150ms 后展开弹出文件夹内容；弹出文件夹超出视口时可滚动浏览（历史默认 15 项自动放宽至 80 项、硬上限 200 项）；右键可在顶部玻璃胶囊原生重命名或切换排序（按修改时间 / 按名称）；已展开后再次左键即折叠关闭（右上角「打开文件夹」与右键仍可打开目录） |
| 在弹出文件夹内滚动 / 按 `↑` `↓` `Home` `End` | 独立滚轮路由只滚动弹出文件夹、不穿透主列表；键盘上下与 `Home` / `End` 移动选中项并自动跟随滚动；顶部/底部柔和渐隐与极细滚动指示条提示可滚动位置 |
| 左键点击应用 / 文件 | 启动目标并自动收起面板 |
| 左键点击面板空白穿透区 | 立即收起面板 |
| 顶部胶囊重命名 / 输入文字 / 新建分组 | `←` / `→`、`Home` / `End`、点击文字定位光标、`Delete`、`Ctrl+Backspace`、`Ctrl+A/C/X/V`；超长文本横向滚动并裁切，中文输入法组合窗与候选窗跟随光标，全选后可直接输入中文覆盖；新建应用分组时复用同一编辑器与 IME |
| 新建 / 管理虚拟应用分组 | 空白处、文件夹或应用行（含 UWP）右键「新建应用分组...」或「新建分组并加入...」，重名会被拒绝；应用行右键可一键加入/移出已有分组（最多展示 6 个分组，超过 6 个时优先展示已加入分组并保留原下标）；虚拟分组内右键「从当前分组移除」，且不提供「移至回收站」；分组增删改原位轻量保存，不重扫全盘 |
| 分组快速勾选组建模式 | 新建分组后自动进入；弹出层右上角「管理」或分组右键「管理成员...」亦可进入；顶部胶囊支持拼音 / 多词空格分词实时筛选，已加入项恒置顶，连续勾选即原位轻量保存，退出时显示完成汇总 Toast |
| 右键应用 / 文件夹 / 面板空白 | 固定或移出 `★ 常用`、置顶 / 置底、排序、重命名、隐藏、新建应用分组、更多系统选项（搜索结果右键不提前收起） |
| 触发高频操作反馈 | 复制路径、隐藏、排序、固定/移除常用、文件夹重命名、切换应用模式、刷新、分组增删与置顶/置底等操作会在列表底部显示玻璃轻量 Toast；保持期停帧，不进入交互命中区，不阻挡点击与自动收起 |
| 点击面板右上角放大镜 / 启用并按下搜索热键（默认 `Alt+Z`） | 进入拼音/多词空格分词实时搜索（结合本地隐私哈希最近启动加权） |
| `↑` / `↓`、`Enter`、`Esc` | 移动选中项、启动当前项、逐级清空搜索或收起面板 |
| 鼠标移出交互区 | 延迟约 250ms 后自动收起 |

<details>
<summary><strong>系统托盘菜单详表</strong>（点击展开全部右键设置项）</summary>

<br />

右键右下角 EdgeWave 蓝色波浪托盘图标可访问全部设置。`v1.2.1` 起菜单按任务重组为 **10 个顶层项**（分隔线不计），全部中英双语白话化，整棵菜单**压回 3 层以内**（高 DPI 下不再层层折返）：

1. **立即展开面板**
2. **暂停贴边唤出**（可勾选）
3. **搜索快捷键 ▸**：启用/停用快捷键（显示当前键位与冲突状态）、更换快捷键...
4. **全屏与免打扰 ▸**：全屏时自动隐藏开关；免打扰名单操作（一键暂不触发/恢复当前前台应用、逐项移除、清空暂停名单；无可用前台应用且名单为空时显示禁用提示）
5. **内容与快捷方式 ▸**：添加快捷方式到 `★ 常用`、添加快捷方式到面板、添加常用文件夹；存在手动添加项时提供「移除自定义快捷方式」子菜单（支持清理失效项），存在隐藏项时提供「恢复已隐藏项目」子菜单（逐项或一键恢复）
6. **应用来源 ▸**：仅桌面图标、全部应用（桌面、开始菜单、商店）、包含微软商店应用
7. **外观与玻璃 ▸**：**明暗模式**（自动（随背景明暗）/ 浅色 / 深色）、**面板玻璃效果**（极简纯色（不抓屏）/ 轻盈毛玻璃 / 晶莹毛玻璃）、**边缘高光强弱**（明亮 / 柔和 / 微光）；图标加玻璃底座、**滑动字母显示气泡**（默认关闭）、高亮与滚动条随壁纸、空桌面时钟与常用；**动态壁纸玻璃刷新**四选一（关闭（省电 · 默认）/ 省电 (1.5秒) / 标准 (0.85秒) / 流畅 (0.5秒)，对应 `appearance.live_backdrop_interval_ms`）
8. **贴边唤出 ▸**：屏幕左侧 / 屏幕右侧、全部显示器外边缘 / 仅主显示器、悬停展开速度（悬停快速展开 (0.06秒) / 悬停适中展开 (0.10秒) / 悬停防误触展开 (0.18秒)）
9. **系统与维护 ▸**：刷新应用与图标、打开配置文件、打开日志目录、**语言 (Language)** 子菜单（跟随系统 (Auto) 默认 / 简体中文 / English，实时切换）、开机自动启动
10. **退出 EdgeWave**

</details>

---

## 隐私与数据

- **100% 本地离线运行**：零遥测、零统计上报、零联网请求，不含任何内置联网更新器（`packaging/` 模板仅是外部 Scoop / WinGet 仓库的元数据）。所有配置、图标缓存与日志仅保存在本机。
- **严格区分「屏幕背景折射采样」与「壁纸主题取色」**：
  - **屏幕背景折射采样（受玻璃密度控制）**：仅在 `crystal`（晶莹玻璃）与 `balanced`（轻盈玻璃）档位下，除在面板展开前抓取触发侧 620 DIP 宽、显示器全高区域的一帧图像外，展开期间若底层窗口切换/最小化、切换壁纸或显式开启「动态壁纸玻璃刷新」（`live_backdrop_refresh = true`，默认关闭；开启后可在托盘四选一：关闭 / 省电 1.5s / 标准 0.85s / 流畅 0.5s，底层对应 `appearance.live_backdrop_interval_ms`，默认 850ms、夹紧 250~5000ms），会优先通过临时 `WDA_EXCLUDEFROMCAPTURE`（不支持时仅事件触发路径回退临时隐藏）零闪烁更新内存中的折射纹理，仅交给 GPU 进行高斯模糊与光学折射合成，**不写入磁盘、不上传、不持久保存**；面板隐藏（普通收起与空桌面时钟与常用隐藏）后立即释放该抓屏纹理，下次展开时再重新抓取。切至 `minimal`（极简纯色）关闭的是这条折射抓屏路径（即使开启 `live_backdrop_refresh` 也不抓屏），仅保留羽化幕与精简的 D2D 半透明表面，且永不触发折射着色器的 `D3DCompile`。
  - **壁纸主题取色（受主题设置控制，独立于玻璃密度）**：主题跟随壁纸（`theme = "auto"`）**默认为开**，`follow_wallpaper_accent = true` 也会启用取色。开启时，静态/幻灯片壁纸通过读取壁纸文件取色，动态壁纸会抓取壁纸宿主窗口帧取色；开启「动态壁纸玻璃刷新」且面板露出纯壁纸时，会复用该帧低分辨率采样更新主题明暗与强调色（仍独立受主题与强调色开关控制）。`minimal` 档不会关闭这条路径。将主题固定为 `light` 或 `dark` 并关闭「高亮与滚动条随壁纸」后，不再进行壁纸取色采样。主列表与弹出层的滚动条颜色统一取自同一调色板取值，随深 / 浅明暗与壁纸强调色平滑联动，属于纯本地配色计算，不产生任何额外采样或数据留存。
- **日志脱敏与轮转**：默认日志保存在 `%LOCALAPPDATA%\EdgeWave\logs\edgewave.log`，默认开启路径脱敏并对单文件做 `1 MiB` 自动轮转；排查故障时可在配置中主动开启 `diagnostic_logging = true`（或环境变量 `EDGEWAVE_DIAGNOSTIC=1`）进入诊断模式。
- **本地最近启动排序记录**：保存在 `%LOCALAPPDATA%\EdgeWave\recent_launches.toml`（上限 64 条，自动淘汰最旧项），**仅存储规范化目标路径的 FNV-1a 64-bit 哈希、启动次数与时间戳，绝不落盘任何原始路径或应用名称**，不上传不联网。
- **文件夹打开联动（Rust Explorer）**：若检测到本机安装了 Rust Explorer，打开文件夹与定位文件动作会转交 `rust-explorer.exe`（定位文件时附带 `--select`），仅在转交启动失败时回退系统打开方式。仅探测以下路径：`%ProgramFiles%\rust-explorer\rust-explorer.exe`、`C:\Program Files\rust-explorer\rust-explorer.exe`、`%LOCALAPPDATA%\Programs\rust-explorer\rust-explorer.exe`。
- **无全局键盘/鼠标钩子**：边缘唤醒采用 30Hz `GetCursorPos` 轮询，不使用 `WH_MOUSE_LL` 或键盘钩子，不替换 `explorer.exe`。

---

## 实测性能

> 底层采用 100% 纯 Rust 原生管线（Direct3D 11 + DXGI + DirectComposition + Direct2D 1.1 + DirectWrite）与 `WS_EX_NOREDIRECTIONBITMAP` 无框透明窗口。以下数据为 `v1.2.1` 正式版 **Release Build CI 权威产物**（MSVC 构建，run `51350932786`，job `158646087891`，自 Release 附件下载的 `EdgeWave-v1.2.1-windows-x64.zip`，SHA-256 `14124a9c7acc13018de286739c083a982f45e5d05556c46a319aae72f5f3afda`）的实机隔离采样结果，未混用本地构建包：隐藏态停帧休眠，但独立边缘监控仍以约 30 Hz 轮询，且本次实测隐藏静置期间仍有 2 个记账 tick 的 CPU 增量，因此不等同于“绝对 0% CPU/GPU”；常驻内存也不是 10–20 MB 级低占用，实测数字如下。

- **测试环境**：Windows 11 家庭版 x64（Build 26300）· 2560×1600 @ 192 DPI（200%，单显示器）· AMD Ryzen 7 8845H（8 核 16 逻辑处理器）· D3D11 硬件加速已启用（Radeon 780M / RTX 4070 Laptop GPU，桌面存在动态壁纸实时帧）
- **采样配置与隔离**：使用全新空配置的默认开箱设置：`glass_density = "crystal"`、`glass_reflection = "soft"`、`theme = "auto"`、`follow_wallpaper_accent = false`、`live_backdrop_refresh = false`、`live_backdrop_interval_ms = 850`、`rail_scrub_bubble = false`（三份自动生成的 `config.toml` 内容一致且 SHA-256 相同：`600ed67d7521259915bde484c7d4140d9c73d1df33971c107c780724ee5de7ff`，各 4,184 字节）。三次运行（A / B / C）各自使用 `%TEMP%` 下全新的隔离 `APPDATA` / `LOCALAPPDATA`，不读写本机日常配置；均以 `--smoke-ms` 启动（跳过单实例唤醒守卫与首次欢迎引导）。运行 A 为 `--smoke-ms 4000 --show`，由冒烟定时器正常退出；运行 B 为 `--smoke-ms 30000`（不加 `--show`），在 T1 后、定时器到点前通过 `PostMessageW(WM_CLOSE)` 主动结束；运行 C 为 `--smoke-ms 25000 --show`，在展开约 +3.0 s 后通过 `PostMessageW(main_hwnd, WM_KEYDOWN=0x0100, wParam=VK_ESCAPE=0x1B, lParam=1)` 触发收起，收起后 +10.0 s 再发送 `WM_CLOSE`。

> **体积与常驻口径**：`v1.2.1` 权威 CI 正式包单文件体积 `2.36 MiB`（`2,477,056` 字节），属于小体积原生应用；这不代表低常驻内存。隐藏冷启动静置约 `61.74 MiB` 工作集（私有约 `59.16 MiB`），本页标题中的“小体积”只指磁盘体积，不替常驻数字背书。

| 指标 | 实测值 | 说明 |
| :--- | :--- | :--- |
| `.exe` 单文件体积 | `2.36 MiB`（`2,477,056` 字节） | Release Build CI（MSVC）权威包内 `EdgeWave.exe`，SHA-256 `7591a66d6d49b81597c1140d550405c9873c8bf8f48c9dd262733373ef3dbcb7`；`opt-level = "s"`, `lto = true`, `strip = true` |
| 发布压缩包 `.zip` 体积 | 约 `0.96 MiB`（`1,007,145` 字节） | 含 `EdgeWave.exe`、`README.md`、`LICENSE`、`THIRD-PARTY-NOTICES.txt`；`SHA256SUMS.txt` 205 字节；ZIP SHA-256 `14124a9c7acc13018de286739c083a982f45e5d05556c46a319aae72f5f3afda`，三条 SHA-256 见 Release 附件 |
| 展开冒烟工作集内存（运行 A，`--smoke-ms 4000 --show`） | +2.0 s 中段主值 `108.94 MiB`（Private `94.83 MiB`） | 全新空配置启动（扫描 42 项桌面图标）并展开面板；主窗与 `ScrimOverlay` 均可见。+1.0 s 为 `108.93 / 94.83 MiB`，+3.0 s 为 `108.94 / 94.83 MiB`（WorkingSet / Private） |
| 隐藏冷启动静置（运行 B，`--smoke-ms 30000`） | T0 / T1 均为 `61.74 MiB`（Private `59.16 MiB`） | 主窗与 `ScrimOverlay` 均不可见（`ScrimOverlay` 矩形 1×1）；T0 约 +10.014 s、T1 约 +22.012 s，实际间隔 11.998 s，工作集、私有内存、句柄、线程均零增长 |
| 隐藏静置 CPU 时间增量（运行 B） | 读数 `31.250 ms / 11.998 s`（单核 `0.2605%`，16 逻辑核心合计 `0.01628%`） | `GetProcessTimes`（kernel + user）；本机记账粒度为 15.625 ms，该增量恰为 2 个 tick，不等同于绝对 0% CPU/GPU |
| 展开后收起回收（运行 C，`--smoke-ms 25000 --show`） | 工作集 `110,268,416 → 97,189,888 B`（回收 `13,078,528 B / 12.47 MiB`）；Private `97,861,632 → 70,746,112 B`（回收 `27,115,520 B / 25.86 MiB`） | 展开 +3.0 s 基线 → 发送 `VK_ESCAPE` 收起（3.87 ms 后主窗与 `ScrimOverlay` 均不可见）→ 收起后 +10.0 s；收起 +0.5 s 为 WorkingSet `97,366,016 B（92.86 MiB）` / Private `70,926,336 B（67.64 MiB）`、GDI/USER `54 / 15`、Handles `627`、Threads `34`，+10.0 s 仍保持隐藏 |
| GDI / USER 句柄数 | 隐藏冷启动 `51 / 13`；展开 +2.0 s `55 / 17`（+3.0 s `55 / 17`）；收起 +10.0 s `54 / 15` | B 组 11.998 s 内 `ΔGDI = 0`、`ΔUSER = 0`，Handles 保持 558、Threads 保持 22；C 组展开时 Handles `632` / Threads `35`，收起后 `627` / `34` |
| `WM_CLOSE` 退出耗时 | B `52.37 ms`，C `58.05 ms`（均 `ExitCode = 0`） | `PostMessageW(WM_CLOSE)` → 进程退出；两者均低于 200 ms，退出日志各 0 条 `[WARN]`（C1 协作式取消与有界抓帧生效） |
| 默认日志脱敏与健康 | 个人/临时路径扫描 `0` 命中；`[ERROR]` 0 条，`[WARN]` 0 条 | A/B/C 日志分别为 1,138 字节/11 行、1,050 字节/10 行、1,138 字节/11 行，各含 1 处 `[已脱敏]` 标记；已扫描本机用户目录、源码仓路径、本地编译缓存与临时目录等，全部 0 命中；无残留测试进程 |

**运行 A：展开冒烟（主窗可见后采样；三个采样点主窗与 `ScrimOverlay` 均可见）**

| 采样点（主窗可见后） | WorkingSet | Private Bytes | CPU 累计 | GDI | USER | Handles | Threads |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| +1.0 s（实际 +1,667.98 ms，主窗可见后 +13.23 ms） | 114,221,056 B（108.93 MiB） | 99,438,592 B（94.83 MiB） | 1,703.125 ms | 55 | 18 | 638 | 37 |
| **+2.0 s（中段主值，实际 +2,668.16 ms，主窗可见后 +13.41 ms）** | **114,229,248 B（108.94 MiB）** | **99,438,592 B（94.83 MiB）** | **1,718.750 ms** | **55** | **17** | **638** | **37** |
| +3.0 s（实际 +3,667.11 ms，主窗可见后 +12.37 ms） | 114,233,344 B（108.94 MiB） | 99,438,592 B（94.83 MiB） | 1,765.625 ms | 55 | 17 | 638 | 37 |

**运行 B：隐藏冷启动静置（`--smoke-ms 30000`，不加 `--show`；主窗与 `ScrimOverlay` 均 `visible=False`）**

| 采样点（进程启动后） | WorkingSet | Private Bytes | CPU 累计 | GDI | USER | Handles | Threads |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| T0 @ +10.014 s | 64,737,280 B（61.74 MiB） | 62,029,824 B（59.16 MiB） | 1,125.000 ms | 51 | 13 | 558 | 22 |
| T1 @ +22.012 s | 64,737,280 B（61.74 MiB） | 62,029,824 B（59.16 MiB） | 1,156.250 ms | 51 | 13 | 558 | 22 |
| **Δ（实际间隔 11.998 s）** | **0 B** | **0 B** | **+31.250 ms** | **0** | **0** | **0** | **0** |

**运行 C：展开后收起静置（`--smoke-ms 25000 --show`；收起触发见上表采样配置）**

| 采样点 | WorkingSet | Private Bytes | CPU 累计 | GDI | USER | Handles | Threads |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 展开 +3.0 s（实际 +3,563.05 ms） | 110,268,416 B（105.16 MiB） | 97,861,632 B（93.33 MiB） | 1,671.875 ms | 55 | 17 | 632 | 35 |
| 收起后 +0.5 s（实际 +4,078.14 ms，主窗/Scrim 均不可见） | 97,366,016 B（92.86 MiB） | 70,926,336 B（67.64 MiB） | 1,671.875 ms | 54 | 15 | 627 | 34 |
| 收起后 +10.0 s（实际 +13,578.95 ms，仍保持不可见） | 97,189,888 B（92.69 MiB） | 70,746,112 B（67.47 MiB） | 1,687.500 ms | 54 | 15 | 627 | 34 |

收起 +10.0 s 相对展开基线回收：工作集 13,078,528 B（12.47 MiB）、Private 27,115,520 B（25.86 MiB）。窗口扩展样式实测：主窗 `0x08200088`（`WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`，不含 `WS_EX_LAYERED`）；`ScrimOverlay` `0x080800A8`（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`，不含 `WS_EX_NOREDIRECTIONBITMAP`），与 `AGENTS.md` 红线 2 一致。运行 B 的 T0/T1 与运行 C 收起后采样均确认主窗与 `ScrimOverlay` 不可见，运行 B 中 `ScrimOverlay` 矩形为 `1×1`。

## 未签名说明

`v1.2.1` 发行包中的 `EdgeWave.exe` **目前未经代码签名证书（EV/OV Authenticode）签名**，首次运行时 Windows SmartScreen 可能会提示「未知发布者」。

1. 可核对同一 Release 附件中的 `SHA256SUMS.txt` 与所下载 zip 的 SHA-256 哈希；确认无误后点击「更多信息」→「仍要运行」继续启动；
2. 若希望完全自行审计与编译，请展开下方「从源码构建」直接构建。

---

## 从源码构建

<details>
<summary>展开查看环境要求、构建命令与产物清单</summary>

<br />

### 环境要求

- **构建环境**：Windows 10/11（x64）；仅表示可在这些系统上编译，不表示成品支持 Windows 10。
- **运行要求**：成品仅支持 Windows 11（x64，推荐硬件加速 GPU），与上方「快速开始」一致。
- Rust 稳定版工具链（`x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc`）
- PowerShell 5.1 或 PowerShell 7+

> `build.rs` 优先调用系统中已有的 `windres` / `x86_64-w64-mingw32-windres` / `llvm-windres`（或 MSVC `rc.exe`）；若环境中未安装资源编译器，会自动回退至内置纯 Rust x86_64 COFF 资源生成器，无需额外依赖即可将 `assets/edgewave.ico` 与版本信息完整嵌入 `.exe`。

### 构建与打包命令

```powershell
# 运行单元测试与静态检查
cargo test
cargo clippy --all-targets -- -D warnings

# 路径脱敏的本地打包（--locked + 路径重映射；先对 staged exe 校验 VersionInfo、图标与已知构建根路径，再生成 zip / SHA256SUMS）
pwsh -File .\scripts\build-release.ps1
```

> **版本唯一真相**：版本只取自 `Cargo.toml` 的 `package.version`（当前 `1.2.1`）。`build.rs` 从 `CARGO_PKG_VERSION` 派生 `ProductVersion` 与 `FileVersion`（数字段取 `主.次.修订.0`，含预发布时设置 `VS_FF_PRERELEASE`）；打包脚本默认版本、包名和 VersionInfo 校验期望均同源，显式传入与 Cargo 不一致的 `-Version` 会直接报错退出。以后改版本，构建链只需修改 `Cargo.toml` 一处，其余自动跟随（页首徽章与下方示例名是当前版本的静态展示文案）。
>
> **路径脱敏的本地打包，不承诺逐字节可复现**：脚本仅通过 `--locked` 固定依赖，并用 `--remap-path-prefix` 脱敏已知构建路径；压缩前对 staged exe 做 VersionInfo、图标与**已知构建根路径扫描**（只筛查已知构建根路径，并非对所有可能路径的穷尽保证）。当前未锁定 Rust 工具链版本，PE 时间戳与 zip 条目 mtime 不受控，`build.rs` 也存在资源编译器与纯 Rust COFF 双产物路径，因此第三方重新构建不保证得到相同 SHA-256。`SHA256SUMS.txt` 用于核对下载/传输完整性，不承诺可复现构建。

产物输出至 `dist/`：
- `dist/EdgeWave-v1.2.1-windows-x64.zip`
- `dist/EdgeWave-v1.2.1-windows-x64/EdgeWave.exe`
- `dist/SHA256SUMS.txt`

</details>

---

## 干净卸载

<details>
<summary>展开查看卸载步骤与数据目录清理说明</summary>

<br />

EdgeWave 不修改 `HKLM` 注册表，不安装系统服务或驱动程序。卸载只需三步：

1. 若曾开启自启，先右键托盘取消勾选「开机自动启动」，并选择「退出 EdgeWave」。
2. 删除 `EdgeWave.exe`（及解压目录）。
3. *(可选)* 删除配置与缓存目录：
   - `%APPDATA%\EdgeWave`（用户配置 `config.toml`）
   - `%LOCALAPPDATA%\EdgeWave`（图标缓存、运行日志与最近启动哈希记录）

</details>

---

## 致谢与许可证

- 本项目以 **MIT License** 开源，完整条款见 [LICENSE](./LICENSE)。
- 液态玻璃原生光学折射与动效模块（`src/core/qyin_glass.rs`、`src/render/glass_renderer.rs` 及 `src/render/glass/`）移植自 [`Qyin24/qyin-liquid-glass`](https://github.com/Qyin24/qyin-liquid-glass) **v2.0.0（MIT License）** 运行库源码；不含该仓库中任何 GPL-3.0-only v1.0 示例、HTML 预览页或第三方摄影素材。
- 完整第三方依赖与许可声明见 [THIRD-PARTY-NOTICES.txt](./THIRD-PARTY-NOTICES.txt)。
- 架构与技术规范文档归档于 [`docs/`](./docs/)。
- 边缘 `A–Z` 波浪滑选与弹出文件夹的交互灵感参考了 Android 端的 Niagara Launcher；EdgeWave 为面向 Windows 11 的纯 Rust 独立实现，不包含对方任何代码或资源，与 Niagara Launcher 及其开发团队无隶属、合作或背书关系。
