use crate::core::i18n::UiLang;

pub const DEFAULT_CONFIG_TOML: &str = r#"config_version = 1              # 配置文件结构版本（兼容旧版缺省此字段）
onboarding_completed = false    # 首次运行轻量欢迎引导是否已完成（旧版缺省此字段默认为 true）
diagnostic_logging = false      # 诊断日志开关（默认关闭并脱敏路径；也可设 EDGEWAVE_DIAGNOSTIC=1）

[edge]
side = "left"                   # "left" | "right"
primary_monitor_only = false    # false（全部外边缘）| true（仅主显示器触发，无视拼接内侧边）
trigger_width_px = 2            # 贴边触发区物理宽度 (px)
vertical_range = [0.16, 0.84]   # 触发区垂直覆盖比例 [上界, 下界]
release_guard_ms = 350          # 鼠标松开后短缓冲 (ms，0 关闭，上限 2000)
hover_delay_ms = 100            # 停靠多久后展开 (ms)
auto_hide_delay_ms = 250        # 离开交互区多久后收起 (ms)
cooldown_after_launch_ms = 400  # 启动后防重触发冷却 (ms)
ignore_fullscreen = true        # 全屏游戏/视频自动屏蔽
fullscreen_blacklist = []       # 额外静默进程名，如 ["cs2.exe"]
hotkey = "Alt+Z"                # 全局拼音搜索热键（也可在托盘右键一键开关/录制更换）
hotkey_enabled = false          # 是否启用全局搜索热键
switch_to_running = false       # 点击普通桌面应用时优先切回已运行窗口（默认关闭；按住 Shift 点击强制新开）

[appearance]
theme = "auto"                  # "auto"（采样触发侧壁纸明暗自适应）| "dark" | "light"
language = "auto"               # 界面语言："auto"（跟随系统）| "zh-CN" | "en-US"
scrim_max_opacity = 0.56        # 贴边最深处羽化幕透明度 (0.2 ~ 0.8)
normalize_icons = true          # 开启图标视觉归一化
icon_style = "liquid_glass"     # "liquid_glass"（超椭圆液态玻璃底座）| "squircle" | "original"
list_density = "cozy"           # 列表视觉密度："cozy"（默认，舒适 42 DIP）| "compact"（紧凑 36 DIP）
glass_density = "crystal"       # 视觉密度："crystal"（晶莹全常驻）| "balanced"（轻盈）| "minimal"（极简羽化，不做折射抓屏）
glass_reflection = "soft"       # 青音液态玻璃 2.0 反光："crystal"（晶莹）| "soft"（默认，柔和）| "subtle"（微光）
desktop_ambient = false         # 壁纸欣赏模式（纯桌面露出时以无暗幕极简时钟+★常用浮现，托盘可一键开关）
ambient_clock_format = "auto"   # 空桌面时钟制式："auto"（跟随系统）| "24h" | "12h"
ambient_clock_only = false      # 空桌面纯时钟档：true 只显示时钟与日期，隐藏分割线与常用应用列表
ambient_position = "edge"       # 空桌面欣赏态位置："edge"（默认，同抽屉触发侧）| "center"（居中）| "opposite"（对侧）
follow_wallpaper_accent = false # 跟随静态/幻灯片/动态壁纸主题色（默认关闭，托盘可一键开启）
live_backdrop_refresh = false   # 动态壁纸实时跟随（默认关闭，开启后展开态零闪烁同步折射与取色）
live_backdrop_interval_ms = 850 # 动态壁纸实时跟随节拍 (ms，范围 150~5000，仅在开启且非 minimal 档生效)
auto_power_saver = true         # 电池与节能自动省电（默认开启；电池供电放慢动态刷新与取色轮询，系统节能模式强制极简玻璃并暂停动态刷新；绝不改写上方 glass_density 保存值）
rail_scrub_bubble = false       # 字母轨滑选悬浮气泡（默认关闭，托盘「外观与玻璃」可开关）
wave_max_offset_px = 6.0        # 波浪最大水平弹出距离 (DIP，收敛在字母轨玻璃滑块内)
wave_sigma_px = 46.0            # 波浪高斯扩散半宽 (DIP)
folder_hover_delay_ms = 150     # 悬停文件夹展开延迟 (ms)
exit_lock_ms = 180              # 斜向移出安全通道锁定时长 (ms)

[favorites]
# 右键任意应用可固定到 ★ 常用，并支持上移/下移调序
apps = []

# 手动补充的快捷方式/程序（也可在面板或托盘右键直接选择文件添加）
# [[custom_apps]]
# name = "示例工具"
# path = "D:\\Tools\\demo.exe"

# 首页 ★ 下方的常用弹出文件夹（默认目录运行时通过 Windows KnownFolder 自动解析，兼容 OneDrive 重定向）
[[folders]]
name = "下载"
kind = "directory"
path = "%USERPROFILE%\\Downloads"
max_items = 15

[[folders]]
name = "文档"
kind = "directory"
path = "%USERPROFILE%\\Documents"
max_items = 15

[[folders]]
name = "图片"
kind = "directory"
path = "%USERPROFILE%\\Pictures"
max_items = 15

[filters]
source = "desktop"              # "desktop"（桌面模式）| "apps"/"all"（应用模式）| 兼容 "desktop+uwp" | "start_menu" | "both" | "uwp"
include_uwp = true              # 当 source 含 apps/all/uwp/start_menu/both 时是否扫描微软商店应用
exclude_keywords = [
  "Uninstall", "卸载", "Help", "帮助", "README", "说明",
  "Release Notes", "Documentation", "文档", "Repair", "修复"
]
hidden_apps = []                # 隐藏的应用名

[overrides]
# 按原名覆写展示名或分组字母，例：
# "NetEase Cloud Music" = { display_name = "网易云音乐", letter = "W" }

[music]
enabled = true                    # 顶部音乐脉动带总开关（关闭时不启动 SMTC 线程）
spectrum_enabled = true           # 按需 WASAPI 音频频谱丝带波浪开关（展开播放时采集，隐藏/节能立即停采）
show_in_ambient = false           # 壁纸欣赏态是否显示（本阶段默认不显示）
paused_hide_minutes = 5           # 隐藏态持续暂停达到该分钟数后，下次展开自动隐匿
ignored_apps = []                 # 忽略的进程名/路径或 AUMID

[updates]
auto_check = false                # 启动后静默检查更新（每 24 小时一次；默认关闭）
"#;

/// 按界面语言生成首次启动的默认配置 TOML（仅在 `config.toml` 不存在时调用）。
pub fn default_config_toml_for_lang(lang: UiLang) -> String {
    match lang {
        UiLang::ZhCn => DEFAULT_CONFIG_TOML.to_string(),
        UiLang::EnUs => DEFAULT_CONFIG_TOML
            .replace("name = \"下载\"", "name = \"Downloads\"")
            .replace("name = \"文档\"", "name = \"Documents\"")
            .replace("name = \"图片\"", "name = \"Pictures\""),
    }
}
