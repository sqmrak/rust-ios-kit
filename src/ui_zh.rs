pub fn translate(text: &str) -> &str {
    match text {
        "Select an option" => "请选择",
        "Main Menu" => "主菜单",
        "Restore/Downgrade" => "恢复或降级",
        "Save SHSH Blobs" => "保存 SHSH",
        "App Management" => "应用管理",
        "Data Management" => "数据管理",
        "Useful Utilities" => "设备工具",
        "Misc Utilities" => "其他工具",
        "Exit" => "退出",
        "Go Back" => "返回",
        "Yes" => "是",
        "No" => "否",
        "Jailbreak Device" => "设备越狱",
        "Attempt Activation" => "尝试激活",
        "Sideload IPA" => "安装 IPA",
        "Pair Device" => "配对设备",
        "Latest iOS (Baseband Check)" => "最新版 iOS（检查基带）",
        "Enter iOS Version" => "输入 iOS 版本",
        "Select Local IPSW" => "选择本地 IPSW",
        "IPSW Downloader" => "下载 IPSW",
        "Onboard Blobs" => "从设备提取 SHSH",
        "Cydia Blobs" => "从 Cydia 获取 SHSH",
        "Convert Raw Dump" => "转换原始转储文件",
        "Install IPA (ideviceinstaller)" => "通过 ideviceinstaller 安装 IPA",
        "List User Apps" => "列出用户应用",
        "List System Apps" => "列出系统应用",
        "List All Apps" => "列出所有应用",
        "Dump App as IPA" => "导出应用为 IPA",
        "Backup" => "备份",
        "Restore" => "从备份恢复",
        "Erase All Content and Settings" => "抹掉所有内容和设置",
        "Connect to SSH" => "连接 SSH",
        "Mount Device" => "挂载设备",
        "Mount Device (Raw File System)" => "挂载设备文件系统",
        "Backup Encryption" => "备份加密",
        "Encryption On" => "启用加密",
        "Encryption Off" => "关闭加密",
        "Change Password" => "更改密码",
        "Enter kDFU Mode" => "进入 kDFU 模式",
        "Enter pwnDFU Mode" => "进入 pwnDFU 模式",
        "SSH Ramdisk" => "启动 SSH 内存盘",
        "Clear NVRAM" => "清除 NVRAM",
        "DFU Mode Helper" => "DFU 模式助手",
        "Update DateTime" => "更新日期和时间",
        "Console" => "控制台",
        "Export Device Info" => "导出设备信息",
        "Export Battery Info" => "导出电池信息",
        "Deactivate Device" => "取消激活设备",
        "Enter Recovery Mode" => "进入恢复模式",
        "Exit Recovery Mode" => "退出恢复模式",
        "Shutdown Device" => "关机",
        "Restart Device" => "重新启动设备",
        "Get iOS Version" => "查看 iOS 版本",
        "Disable Exploit" => "停用漏洞利用",
        "Enable Exploit" => "启用漏洞利用",
        "Install alloc8 Exploit" => "安装 alloc8",
        "Hacktivate Device" => "绕过激活",
        "Revert Hacktivation" => "撤销绕过激活",
        "Cydia App Install" => "通过 Cydia 安装应用",
        "Multipatch Option" => "多重补丁",
        "Keep Finder Disabled" => "保持禁用访达",
        "No device connected" => "未连接设备",
        "Sorry, there is no picture of your device ;(" => "抱歉，没有此设备的图片",
        "Previous model" => "上一款",
        "Next model" => "下一款",
        "Resize terminal" => "请调整终端大小",
        "↑↓ Navigate   Enter Select   Esc Back   F2 Language" => "↑↓ 移动   Enter 选择   Esc 返回   F2 语言",
        "↑↓ Navigate   Enter Select   Esc Back   F2 Language   F3 Colors" => "↑↓ 移动   Enter 选择   Esc 返回   F2 语言   F3 颜色",
        "↑↓ Enter  Esc  F2  F3 Colors" => "↑↓ Enter  Esc  F2  F3 颜色",
        "Colors" => "颜色",
        "Background" => "背景",
        "Text" => "文字",
        "Accent" => "强调色",
        "Selected text" => "选中文字",
        "Enter Apply   Esc Cancel" => "Enter 应用   Esc 取消",
        "↑↓ Color   Enter Edit   Del Reset   Esc Back" => "↑↓ 颜色   Enter 编辑   Del 重置   Esc 返回",
        "Custom" => "自定义",
        "Auto" => "自动",
        "↑↓ Enter  Esc  F2 Language" => "↑↓ Enter  Esc  F2 语言",
        "Press Enter/Return to continue (or press Ctrl+C to cancel)" => "按回车键继续，或按 Ctrl+C 取消",
        "Select your option:" => "请选择：",
        "Invalid option. Enter the number shown in the list." => "选项无效，请输入列表中的数字。",
        "Enter y or n." => "请输入是或否。",
        "Select Y to continue, N to cancel" => "输入 Y 继续，输入 N 取消",
        "Do you want to continue?" => "是否继续？",
        "Enter the iOS version (eg. 10.3.3): " => "输入 iOS 版本（例如 10.3.3）：",
        "Enter the iOS version: " => "输入 iOS 版本：",
        "Enter the path to the IPSW file: " => "输入 IPSW 文件路径：",
        "Enter a saved SHSH path (press Enter to look it up): " => "输入 SHSH 路径（按回车键查找）：",
        "Enter the raw dump path: " => "输入原始转储文件路径：",
        "Enter the iOS version recorded in the dump: " => "输入转储文件中的 iOS 版本：",
        "Enter the build recorded in the dump: " => "输入转储文件中的构建号：",
        "Enter the ramdisk build ID (or press Enter for the default): " => "输入内存盘构建号（按回车键使用默认值）：",
        "Enter the path to the IPA file: " => "输入 IPA 文件路径：",
        "Enter the IP address of the device: " => "输入设备的 IP 地址：",
        "Enter the SSH password (press Enter for alpine): " => "输入 SSH 密码（按回车键使用 alpine）：",
        "No device mode is enabled." => "已启用无设备模式。",
        "Finding device in Normal mode..." => "正在查找正常模式下的设备…",
        "Finding device in Recovery/DFU mode..." => "正在查找恢复或 DFU 模式下的设备…",
        "Manual device/ECID entry is enabled." => "已启用手动输入设备和 ECID。",
        "Enter device type (eg. iPad2,1): " => "输入设备类型（例如 iPad2,1）：",
        "Enter device model (without ap, eg. n71): " => "输入主板型号（不含 ap，例如 n71）：",
        "Enter device ECID (must be decimal): " => "输入设备 ECID（十进制）：",
        "The ECID must be a decimal number." => "ECID 必须是十进制数字。",
        "Enter the build ID (eg. 12H321): " => "输入构建号（例如 12H321）：",
        "This will deactivate the device." => "此操作将取消激活设备。",
        "This erases all content and settings and returns the device to the setup screen." => "此操作将抹掉所有内容和设置，并返回初始设置界面。",
        "Type \"Yes, do as I say\" to proceed: " => "输入“Yes, do as I say”以继续：",
        "Entering recovery mode..." => "正在进入恢复模式…",
        "Action canceled" => "操作已取消",
        "Target" => "目标",
        "Selected IPSW" => "已选 IPSW",
        "Erase all content and settings on the device?" => "要抹掉设备上的所有内容和设置吗？",
        "Just Boot" => "仅引导启动",
        "Run uicache" => "运行 uicache",
        "Install udev Rules" => "安装 udev 规则",
        "Dump Activation Records" => "导出激活记录",
        "Dump Baseband" => "导出基带",
        "(Re-)Install Dependencies" => "安装或重新安装依赖项",
        "Install TrollStore" => "安装 TrollStore",
        "Tethered Restore" => "引导式恢复",
        "Try Again" => "重试",
        "Continue Without a Device" => "不连接设备继续",
        "No Device Found" => "未找到设备",
        "Hold TOP and HOME buttons." => "同时按住顶部按钮和主屏幕按钮。",
        "Release TOP button and keep holding HOME button." => "松开顶部按钮，继续按住主屏幕按钮。",
        "Hold SIDE and HOME buttons." => "同时按住侧边按钮和主屏幕按钮。",
        "Release SIDE button and keep holding HOME button." => "松开侧边按钮，继续按住主屏幕按钮。",
        "Hold SIDE and VOL DOWN buttons." => "同时按住侧边按钮和音量减小按钮。",
        "Release SIDE button and keep holding VOL DOWN button." => "松开侧边按钮，继续按住音量减小按钮。",
        "Hold TOP and VOL DOWN buttons." => "同时按住顶部按钮和音量减小按钮。",
        "Release TOP button and keep holding VOL DOWN button." => "松开顶部按钮，继续按住音量减小按钮。",
        "Press the VOL UP button now." => "立即按一下音量增大按钮。",
        "Press the VOL DOWN button now." => "立即按一下音量减小按钮。",
        "Press and hold the SIDE button." => "按住侧边按钮。",
        "Press and hold the TOP button." => "按住顶部按钮。",
        "Press and hold VOL DOWN and SIDE buttons." => "同时按住音量减小按钮和侧边按钮。",
        "Press and hold VOL DOWN and TOP buttons." => "同时按住音量减小按钮和顶部按钮。",
        "Get ready to enter DFU mode. Start the countdown?" => "准备进入 DFU 模式。开始倒计时吗？",
        "Start DFU mode now?" => "现在进入 DFU 模式吗？",
        "Failed to detect DFU mode. Would you like to retry?" => "未检测到 DFU 模式。重试吗？",
        "Is the device in pwned DFU mode now?" => "设备已进入 pwned DFU 模式吗？",
        "Connect the Apple TV to power and to the computer with a micro-USB cable." => "将 Apple TV 接通电源，并用 micro-USB 线连接电脑。",
        "Hold Down and Menu until the light flashes very quickly, about 6 seconds, then release." => "同时按住向下键和菜单键约 6 秒，直到指示灯快速闪烁后松开。",
        "Right away hold Play and Menu until the light flashes very quickly, then release." => "立即同时按住播放键和菜单键，直到指示灯快速闪烁后松开。",
        "Connect the Apple TV to power and to the computer with a USB-C cable." => "将 Apple TV 接通电源，并用 USB-C 线连接电脑。",
        "Hold Menu and Play until the light flashes rapidly, about 6 seconds, then release." => "同时按住菜单键和播放键约 6 秒，直到指示灯快速闪烁后松开。",
        "Restore Options" => "恢复选项",
        "Skip IPSW Verification" => "跳过 IPSW 验证",
        "Jailbreak Option" => "越狱",
        "Verbose Boot" => "显示详细启动信息",
        "Memory Option" => "使用内存",
        "Disable Baseband Update" => "禁用基带更新",
        "Activation Records Option" => "激活记录",
        "Skip Blob Check" => "跳过 SHSH 检查",
        "Use Pwned DFU" => "使用 pwned DFU",
        "Run this command in a terminal, then continue." => "请在终端运行此命令，然后继续。",
        "Light or dark" => "浅色或深色主题",
        "Animations" => "动画",
        "Log" => "日志",
        "Folders" => "文件夹",
        "Saved files" => "已保存的文件",
        "SHSH blobs" => "SHSH 文件",
        "Images" => "固件",
        "You can drop a file on the window" => "可将文件拖到此窗口",
        "Cancel" => "取消",
        "Browse" => "浏览",
        "Result" => "结果",
        "Continue" => "继续",
        "Working" => "正在处理",
        "Stop" => "停止",
        "Stop the running tool?" => "停止正在运行的工具吗？",
        "Stopping during a restore can leave the device unbootable until it is restored again." => "中断恢复可能导致设备无法启动，需再次恢复才能使用。",
        "Keep running" => "继续运行",
        "Something went wrong" => "出现错误",
        "Output of the tools appears here" => "工具的输出将显示在这里",
        "Model" => "型号",
        "Name" => "名称",
        "Identifier" => "标识符",
        "Board" => "主板",
        "Last iOS" => "最新 iOS",
        "Screen" => "屏幕",
        "How to enter DFU mode" => "如何进入 DFU 模式",
        "s" => "秒",
        "Close" => "关闭",
        "Clear" => "清空",
        "Save to file" => "保存到文件",
        "Copy" => "复制",
        "Language" => "语言",
        "Home button" => "有主屏幕按钮",
        "No Home button" => "无主屏幕按钮",
        "Latest iOS" => "最新版 iOS",
        "WARNING" => "警告",
        "Error" => "错误",
        "OK" => "确定",
        "Normal" => "正常模式",
        "Recovery" => "恢复模式",
        "no device found, connect the iOS device to proceed" => "未找到设备，请连接 iOS 设备。",
        "* Make sure the device is trusted and unlocked" => "* 请解锁设备并信任此电脑",
        "* On Linux check that usbmuxd is running" => "* 在 Linux 上请检查 usbmuxd 是否正在运行",
        "* Try another USB port or cable, then restart the computer" => "* 请尝试其他 USB 端口或数据线，然后重新启动电脑",
        _ => text,
    }
}

pub const HELP: &str = "rust-ios-kit

用法：rust-ios-kit [选项]

通用选项：
    --help                    显示帮助
    --lang=<en|ru|zh>         界面语言
    --no-animation            关闭菜单动画
    --tui-colors=<role=hex>   设置菜单颜色，以逗号分隔
    --no-color                禁用颜色
    --old-menu                使用编号菜单
    --no-device               在未连接设备时打开菜单
    --debug                   显示命令和调试信息
    --device=<type>           指定设备类型
    --ecid=<ecid>             指定十进制 ECID
    --model=<model>           指定主板型号
    --entry-device            手动输入设备信息
    --dfuhelper               打开 DFU 模式助手
    --disable-usbmuxd         不在 Linux 上启动内置 usbmuxd
    --enable-sudoloop         在 Linux 上通过 sudo 运行工具
    --exit-recovery           尝试退出恢复模式
    --kdfu                    进入 kDFU 模式
    --no-finder               禁用访达设备检测
    --pwn                     进入 pwnDFU 模式
    --skip-verify             跳过 IPSW 验证
    --sshrd                   启动 SSH 内存盘
    --sshrd-menu              返回 SSH 内存盘菜单

32 位设备：
    --activation-records      提取并添加激活记录
    --build-id=<build>        SSH 内存盘或引导启动的构建号
    --bootargs=<bootargs>     启动参数
    --dead-bb                 禁用基带更新且不提取基带
    --disable-actrec          不添加激活记录
    --disable-bbupdate        禁用基带更新并提取基带固件
    --enable-stashing         启用 Cydia stashing
    --ipsw-hacktivate         创建 IPSW 时绕过激活
    --ipsw-verbose            显示详细启动信息
    --jailbreak               启用越狱选项
    --just-boot               引导启动指定构建号的系统
    --multipatch              应用电量计和无效签名补丁
    --memory                  创建 IPSW 时使用内存
    --pwned-dfu               假定设备已进入 pwnDFU 模式
    --pwned-recovery          假定设备已进入 pwned recovery 模式
    --ra1n-timeout=<value>    设置 RA1N_ABORT_TIMEOUT
    --skip-first              跳过 powdersn0w 第一阶段

支持 checkm8 的 64 位设备：
    --skip-blob               向 futurerestore 传递 --skip-blob
    --use-pwndfu              向 futurerestore 传递 --use-pwndfu

默认路径：
    IPSW: <project>/<name>.ipsw
    SHSH: <project>/saved/shsh/<name>.shsh";
