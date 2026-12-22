<h1 align="center">
  <img src="web/public/cursor.svg" width="40" height="40" align="top" alt=""> Omni Arrow
</h1>

<p align="center"><strong>一套键鼠，跨屏控制多台电脑。</strong></p>

<p align="center"><a href="README.md">English</a> · <strong>简体中文</strong> · <a href="docs/README.ja.md">日本語</a></p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/desk-still.svg">
    <img src="docs/desk.svg" alt="键盘固定在 Windows 上，鼠标在 Linux、Windows 和 macOS 之间移动">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64-setup.exe"><img src="docs/get-windows.svg" alt="下载 Windows x64 安装程序" width="196"></a>
  <a href="https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.dmg"><img src="docs/get-macos.svg" alt="下载 macOS 通用 DMG" width="196"></a>
  <a href="#linux-选包"><img src="docs/get-linux.svg" alt="选择 Linux x64 或 ARM 安装包" width="196"></a>
</p>

<p align="center">
  <a href="https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6">v0.9.6</a> ·
  <a href="#安装与启动">全部下载</a> ·
  <a href="docs/quick-start.zh-Hans.md">快速上手</a> ·
  <a href="#看懂屏幕之间的连线">连线动效</a>
</p>

**在 Windows 上打字，在 Mac 上滚动文档。** 鼠标移过屏幕边缘就能操作另一台电脑。按 <kbd>F11</kbd> 可以固定键盘，按 <kbd>F12</kbd> 随时收回键鼠。

Omni Arrow 是一款开源的局域网键鼠共享工具，支持 Windows、macOS 和 Linux。每台电脑都保留自己的桌面和应用。设备直接加密连接，无需账号、云服务或外接切换器。

[界面预览](docs/console.png) · [深色外观](docs/desktop-dark.png) · [常见问题](docs/troubleshooting.md#中文) · [构建](#从源码构建)

## 安装与启动

在每台电脑上安装相同版本。Linux 需要 X11 桌面。

| 平台 | 下载方式 |
| --- | --- |
| **Windows** x64 | [安装程序](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64-setup.exe) · [便携 ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64.zip) |
| **macOS** 12 及以上 | [公证版 DMG](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.dmg) · [ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.zip) |
| **Linux** x64 和 ARM | [按系统架构选择安装包](#linux-选包) |

[SHA-256 校验清单](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/SHA256SUMS.txt) · [校验方法](docs/troubleshooting.md#checksums)

Windows 安装版和便携版均未做 Authenticode 签名，系统可能显示「发布者未知」。请核对下载来源和校验值。

<details>
<summary><strong>Windows 安装位置、便携版与卸载</strong></summary>

运行安装程序，或解压便携 ZIP 后双击 `omniarrow.exe`。托盘里的蓝色箭头和桌面快捷方式都能重新打开窗口。

**Windows 安装版** 会显示完整路径。点 **更改** 选择本地文件夹，应用会放在其中的 `Omni Arrow` 子目录。默认加入开始菜单，可选桌面快捷方式和登录后后台启动。更新沿用当前目录。便携版直接解压即可。两版共用当前账户的配置，请先退出旧程序再切换。卸载保留配对与偏好，移交电脑前请先撤销授权并移除配对。[安装和迁移说明](docs/windows.md)

</details>

<details>
<summary><strong>Mac 安装与系统权限</strong></summary>

打开 DMG，把左侧的 Omni Arrow 拖到右侧的文件夹。复制完成后，从「应用程序」启动。以后可点击屏幕顶部菜单栏的箭头重新打开。Intel 和 Apple 芯片的 Mac 共用一个安装包。[查看拖放示意图](docs/mac-install.png)

**Mac 权限**　在「系统设置 → 隐私与安全性 → 辅助功能」中允许 Omni Arrow。列表里找不到时，点击「＋」并选择「应用程序」里的正式版。只有 Mac 做主机时还需要「输入监控」。如果系统询问是否允许本地网络，请按需授权。授权后从菜单栏退出应用再重新打开。正式 DMG 和 ZIP 已经 Developer ID 签名和 Apple 公证。自行构建的临时签名包可能被 [Apple 的安全检查](https://support.apple.com/zh-cn/102445) 阻止，请保留系统安全设置。

</details>

### Linux 选包

按正在使用的系统选择架构。同一块开发板安装不同系统可能需要不同的包。Debian 系可用 `dpkg --print-architecture` 查询。其他系统可参考 `uname -m`。

| 系统架构 | 安装包 |
| --- | --- |
| **x64** | [amd64.deb](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_amd64.deb) · [tar.gz](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-x64.tar.gz) |
| **ARM64** | [arm64.deb](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_arm64.deb) · [tar.gz](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-arm64.tar.gz) |
| **ARMv7 硬浮点** | [armhf.deb](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_armhf.deb) · [tar.gz](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-armv7hf.tar.gz) |

在 Debian、Ubuntu 或 Raspberry Pi OS 上，用系统软件安装器打开对应的 `.deb`，安装后从应用菜单启动。其他发行版请解压 `.tar.gz`，在图形会话中运行 `./omniarrow`。

<details>
<summary><strong>查看常见机型和系统要求</strong></summary>

- **x64** 适合常见的 Intel 和 AMD 电脑，系统架构为 `x86_64`。
- **ARM64** 对应 `aarch64`，例如运行 64 位系统的树莓派、ARM 笔记本、香橙派或 Jetson。
- **ARMv7 硬浮点** 适合 ARMv7-A 及以上的 32 位硬浮点系统，例如 `armv7l`、`armv8l`。

**需要 X11 桌面。** 在图形桌面的终端里运行 `echo "$XDG_SESSION_TYPE"`，结果应为 `x11`。若为 `wayland`，此版不支持全局键鼠共享。新版 [Raspberry Pi OS 默认使用 Wayland](https://www.raspberrypi.com/documentation/computers/configuration.html#switch-between-wayland-and-x11)。仅有 XWayland、无图形桌面的 Lite 系统、ARMv6 均不适用。桌面窗口需要 glibc 2.28 或更高版本、X11 和 OpenGL 图形库。程序已内置中日文界面所需的备用字形。要显示更多自定义设备名，建议安装 Noto Sans CJK。推荐使用系统安装器安装 `.deb` 以获取依赖。

</details>

## 第一次连接

![连接引导询问键鼠实际接在哪台电脑上](docs/guide.zh.png)

1. 在每台电脑上打开 Omni Arrow。连接实体键鼠的电脑是主机，接受控制的电脑是接收端。引导中分别选 **接在这台电脑上** 和 **接在另一台电脑上**。可以点 **稍后设置**，以后通过 **设置 → 重新查看使用引导** 再打开。
2. 在主机上选择接收端实际所在的方向。若跳过引导，点 **添加设备**。也可以直接点布局中的 **＋** 预选方向。点 **创建邀请**，应用自动选择网络。
3. 在另一台电脑上输入主机的 **六位连接码**，字母大小写均可，空格可省略，然后点 **连接主机**。若跳过引导，可从右上角 **连接主机** 进入。也可以粘贴主机的局域网地址。两边显示相同的三组配对码、设备名也符合预期时，在两边确认。邀请和确认各有 90 秒时限。
4. 在主机上拖动任意屏幕，包括本机。靠近时边缘自动吸附，拖到另一块屏幕中心可交换位置。按 **Esc** 取消本次拖动。
5. 鼠标穿越相应边缘即可进入，沿来时的边缘移回主机。垂直或水平落点按两块屏幕的尺寸比例换算。按住鼠标拖动时不会跨屏。

连接码用于在局域网内找到主机。相同地址的连接码相同，不具有保密或验证身份的作用。若两边配对码不一致或设备陌生，请取消。若自动选择的网络不通，在主机停止共享，重新添加设备，在 **网络选项** 中刷新并选择与另一台电脑相同的网络。主屏本机卡片下方显示当前地址，点击双页图标即可复制。

[创建邀请](docs/create-invite.png) · [查看连接码](docs/connection-code.png) · [手动选择网络](docs/network-options.png) · [地址列表](docs/network.png) · [设置与外观](docs/settings-dark.png)

**主机点一次，全桌一起停。** 两端都使用 0.8.4 或更新版本时，在主机点 **停止共享**，所有接收端都会释放按键和鼠标按钮，停止画面传输。保持应用打开，在主机点 **启动共享**，等待中的设备会重新核验身份并自动连回。

断线重连默认开启。某台电脑暂时不想加入，在那台电脑点 **断开连接** 或 **取消重连**。下次需要时手动连接。主机地址变化也要手动连接。若希望退出应用后再打开就恢复，请在各台电脑的 **设置 → 设备与连接** 中开启 **启动应用时恢复上次共享**。此项默认关闭，手动停止会清除本机的启动目标。

在 Mac 上选择 **后台运行** 后，连接继续，菜单栏图标保留，应用的运行图标从 Dock 隐藏。从菜单栏打开窗口即可恢复。如果你把图标固定在了 Dock，固定的快捷方式仍会保留。

首次连接时，若刚在系统弹窗中允许了本地网络访问，请再点一次 **连接主机**。如果仍不可达，检查主机选择的网卡、地址及防火墙对 Omni Arrow 的入站许可。

### 把三台电脑排成一行

两端都使用 0.8.3 或更高版本时，接收端会显示自己相对主机的方向和错位距离，还能看到鼠标和键盘分别由哪台设备接收、当前跟随模式和固定状态。其他接收端的名称和位置只留在主机。旧版主机仍能传送键鼠，但无法同步布局。

拖动时，屏幕边缘的亮段会标出可以跨屏的范围。松手后路线生效。三台电脑摆成 L 形时，轻微错位不会多出一条斜线。只有两台设备时，斜放或拉远也能跨屏。

在线且可操作的屏幕之间显示蓝色连线。亮点随键鼠切换移动，屏幕上的键鼠图标分别标出输入去向。空位、离线和已暂停的设备用虚线表示。[查看切换动图](docs/board-demo.gif)

![两台接收端排在主机右侧，键鼠可以沿连线依次跨屏](docs/screen-row.png)

在主机上拖动任意屏幕，包括本机。靠近时自动吸附，拖到另一块屏幕中心会交换位置。拖动中看蓝线预览路线，松开后生效，按 **Esc** 取消。拉远仍可跨屏。例如，两台电脑都在主机右侧并且一上一下，从主机右边缘偏上的位置移出就到上面那台，从偏下的位置移出就到下面那台。

- 拖动空白处平移，滚轮围绕指针缩放，双击空白处或按 **F** 显示全部。左下角可定位本机、撤销或重做移动。
- 在主机单击或右键点对方屏幕，选 **暂停键鼠** 会保留连接和正在互看的画面。点卡片上的 **恢复** 即可继续。选 **断开此设备** 只结束这台设备的连接，保留配对和位置。按 **F12** 随时收回键鼠。

布局保存在主机，调整位置不会强制收回键鼠。可用「屏幕布局」旁的「自动排列」重新整理。单台暂停会保存到下次连接，恢复时不会抢走当前输入。

### 跨屏时光标在哪里

Windows 做主机时，鼠标离开后本机指针暂时隐藏，键盘仍可留在当前窗口。移回或按 **F12** 可收回指针。Mac 上，后台应用无法保证完全隐藏其他应用的光标。Omni Arrow 会把闲置指针停在主屏底边、避开四角，使用触控板可直接移走。断开共享时，如果指针仍在停靠位置，程序会尝试恢复原位。

### 看懂屏幕之间的连线

在 **设置 → 偏好设置 → 连线动效** 中选择。每台电脑单独记住设置，切换样式不会开启画面共享。

| 示例 | 连线动效 |
| :---: | --- |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/link-breathe-still.svg"><img src="docs/link-breathe.svg" width="350" alt=""></picture> | **呼吸**（默认）· 两道亮纹舒展再收回，表示可以跨屏。交接键鼠时，光点移向目标。 |
| <img src="docs/link-still.svg" width="350" alt=""> | **静态** · 平时连线静止，减少干扰和 CPU 占用。拖动屏幕或交接键鼠时仍有动效。 |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/link-traffic-still.svg"><img src="docs/link-traffic.svg" width="350" alt=""></picture> | **传输方向** · 有新活动时才显示箭头。蓝色单箭头表示键鼠，青绿色双箭头表示预览图。箭头速度与网速无关。 |

[三机实测](docs/verification-0.9.2.zh-CN.md) · Windows 同时与 Mac 和 Jetson 实时互看。「呼吸」和「传输方向」稳定时画布每秒约更新 60 次，缩略图每秒最多更新一次。六核 Jetson 从「呼吸」切到「静态」后，应用平均 CPU 占用从整机的 12.74% 降至 0.49%。

## 用壁纸分辨设备

如果 Mac 提示「数据访问被阻止」或没有可用封面，在发送端打开 **权限引导**，点 **选择图片或视频…**，选择本地文件或导出的副本。先看静态缩略图，核对接收设备或「仅在本机显示」再确认。应用只在内存中保留本次封面，不发送原文件或路径。也可以保留默认图，或在 **隐私与安全性 → 文件与文件夹** 中检查原壁纸的权限。只有实时屏幕需要录屏权限。 [各项权限的用途](docs/quick-start.zh-Hans.md#mac-提示需要权限时)

点 **本机屏幕** 或 **设备画面**，第一行仅设置自己的卡片。默认使用内置插画，配对不会打开画面。想看另一台电脑，在主机上点那台电脑的屏幕，选择 **设置设备画面**。两台电脑都要使用支持互看邀请的原生应用。

| 布局中显示 | 会看到什么 | 资源开销 |
| --- | --- | --- |
| 默认图 | 原来的内置插画 | 无画面采集和传输 |
| 桌面壁纸 | 当前壁纸的静态封面，Mac 也可以自选图片或视频生成封面 | 首次发送一张。自动封面约每 30 秒复查一次，自选封面仅在本次有效 |
| 实时屏幕 | Windows 和 macOS 主屏幕，Linux 的整个 X11 桌面，可能包含通知和私人内容 | 192 × 108，每秒最多一张，每路约 0.34 Mbps。采集开销因系统、分辨率和设备数量而异 |

1. 在 Windows 点 **Mac 的屏幕 → 设置设备画面 → 互看桌面壁纸 → 邀请互看壁纸**。
2. Mac 首页会显示发起设备和画面类型。点 **查看邀请**，核对后选 **同意互看壁纸**。双方都会显示彼此的封面。
3. 想换成实时画面，打开对方的画面设置，选 **互看实时屏幕** 并再次确认。发送新邀请会结束原画面，壁纸授权不能用于查看窗口。Mac 首次使用可能需要 [系统录屏权限](https://support.apple.com/zh-cn/guide/mac-help/mchld6aa7d23/mac)。
4. 如只需要单向查看，先选 **只看对方** 再选要请求的画面。本机不会发送画面，对方仍需明确允许。邀请两分钟后过期。

**记住互看选择**　互看成功后，应用会记住上次选择的设备和画面类型。默认仍要确认。两台电脑在各自的确认页都勾选 **重连后自动互看**，下次身份和画面类型都匹配时才会自动恢复。壁纸和实时屏幕不能互相替代，单向查看不会获得自动发送权限。

多台设备共用一条[画面横幅](docs/sharing.png)。点设备数量可[逐台管理](docs/sharing-manager.png)。**停止全部发送** 会停止本机发送并取消对应设备的自动互看，保留只看对方的画面和键鼠连接。

**结束互看** 会撤销本机对这台设备的自动互看许可，键鼠连接保留。离线时可以在 **设置 → 设备与连接** 中逐台撤销。Windows 托盘和 Mac 菜单栏的 **停止发送画面** 会撤销所有自动互看许可。图像只在内存中处理。

**打开弹窗时**，壁纸保留，实时画面继续更新。切到其他应用也一样。只有最小化或选择 **后台运行** 才会暂停接收，返回窗口后自动获取新画面。已授权的发送仍可继续。

无法读取壁纸时保留默认图，绝不自动切换到截屏。Windows 上，检测到 Wallpaper Engine 时会尝试读取主屏项目声明的本地静态封面，不执行壁纸项目，也不播放视频。没有可用封面就显示默认图。在 macOS 上，Dynamic Wallpaper 运行时，如果系统当前 JPEG 与它的视频目录内的同名 MP4 能严格匹配，会尝试从本地视频选一张细节清晰的静态封面。极暗的视频封面会适度提亮暗部，原文件保持不变。不会遍历素材库。其他动态壁纸可能只提供系统底图。要查看桌面当前状态，请另行选择并授权实时屏幕。Linux 支持常见 GNOME、Cinnamon、MATE 和 Xfce 配置，需要可用的桌面设置工具和能通过系统服务确认解锁状态的本地 X11 会话。检测到锁屏或无法确认会话状态时暂停。系统休眠时无法继续采集，预览超时会恢复默认图。Linux 检测到显示器进入节能休眠时会暂停发送。仅关闭显示器的物理开关时，系统可能仍在提供画面。

[本机预览](docs/device-views.png) · [双方互看](docs/view-options.png) · [只看对方](docs/view-oneway.png) · [收到邀请](docs/view-invitation.png) · [卡片示例](docs/view-covers.png)

## 键盘应该跟到哪里

**管理员窗口在前台时跨不过去？** 可以先切回普通窗口。需要保留管理员窗口焦点时，在 Windows 主机打开 **设置 → 偏好设置 → 增强兼容模式 → 本次开启**，核对后确认 Windows 提示。只有键鼠组件会获得管理员权限，停止共享后自动关闭。 [Windows 使用说明](docs/windows.md#简体中文)

**Windows 做主机时，建议把主机和接收端都更新到 0.9.6。** 如果按住键时键盘失去响应，即使鼠标或画面仍在更新，接收端也能主动松键。若看到松键提示，松开实体按键后再按一次。

**一台电脑接了多块屏幕？** 画布上仍用一张卡片。把鼠标移向相邻电脑所在方向的最外侧屏幕边缘。两端都使用 0.9.6 时，落点会跳过没有屏幕的空隙。旋转或插拔显示器时，正在拖动的鼠标会松开。等布局稳定后，重新移过去再单击。

| 模式 | 鼠标跨屏时 | 键盘什么时候跟过去 |
| --- | --- | --- |
| **智能跟随**（默认） | 普通移动会一起切换。如果刚刚还在打字，只有鼠标过去 | 跨屏前 0.9 秒内有文字类按键，或仍按着按键时，松开后在目标屏幕左键单击。等待和滚轮都不会改变键盘去向 |
| **点击跟随** | 只有鼠标过去 | 在目标屏幕左键单击 |
| **始终同步** | 键鼠一起过去 | 每次成功跨屏时 |

想回到主机打字时，把鼠标移回来，单击主机的输入框即可。若已固定键盘，按 **F12** 同时收回键鼠。

**从一台接收端切到另一台。** 在 Mac 输入完，移动到 Linux 并左键单击输入框。未固定键盘时，应用会结束上一台设备上的普通长按。按着组合键时先松开。用 Windows 控制 Linux 时，长按的延迟和重复速度由 Linux 桌面设置决定。

如果 Windows 提示「键盘输入中断」，先松开按键，核对当前输入框，再跨屏继续。连接和布局会保留。应用不会把去向不确定的按键补发给另一台电脑。

跟随偏好保存在本机。直接从 **键盘** 下拉框选设备会临时固定键盘。之后即使在另一台电脑点击，键盘也留在原处。控制台上的鼠标与键盘图标分别标出当前目标。

- **F11** 固定当前键盘目标。固定期间修改跟随偏好不会转移键盘。再次按下让键盘回到鼠标所在的设备，并恢复所选模式。
- **F12** 立即把键盘和鼠标都带回主机并解除固定。部分笔记本需同时按 Fn。
- 切换设备时释放远端按键。断连时，如果断开的设备正接收任一种输入，键鼠一起返回本机。发生网络中断时请给心跳检测约 3 秒。
- 使用密码、命令行或生产系统前，先确认键盘图标所在设备。需要确定的切换时机时使用点击跟随或固定键盘。

## 使用偏好与更新

设置顶部的书本图标可以重新打开引导。鼠标停在图标上可查看用途。**偏好设置** 调整连线动效和外观，**[设备与连接](docs/settings-devices.png)** 管理名称、重连和自动互看，**网络** 顶部可以刷新地址。

### 应用内更新

新用户默认每天自动检查更新，升级时保留原选择。打开「设置 → 软件更新」，检查期间会显示旋转进度环，完成后直接显示结果。「设置」图标出现蓝点时，点开即可查看新版本。下载和安装分别由你确认。

**已经在用支持应用内更新的版本？** 打开 **设置 → 软件更新**，点 **检查更新**。升级会保留原有偏好。如果旧版保存的是关闭状态，想收到提醒就勾选 **每天自动检查更新**。

1. **查看版本**。应用从 GitHub 获取版本信息。自动检查间隔为 24 小时，窗口隐藏时会等到下次打开再检查。随时可以手动检查。
2. **下载更新**。应用会核对更新签名和适合本机的文件。
3. **重启并更新**。先停止共享或断开连接，再确认安装。应用所在目录需要可写。Debian 版会打开系统安装程序，由你确认安装。

**升级后恢复连接。** 主机手动停止后，重启不会自动开启共享。先在主机点 **启动共享**，保留在等待状态且启用重连的接收端会验证主机并重新连接。接收端也重启了且没有开启启动时恢复时，在 **连接主机** 中选择保存的主机。

[查看更新页面](docs/updates.zh-Hans.png) · [更新与校验机制](docs/updates.md)

<details>
<summary><strong>从 0.5、0.6 或 0.7 升级</strong></summary>

从 0.6.1 或更早版本升级，先退出旧版，手动安装一次 0.9.6。之后可以在应用中更新。

**从 0.6、0.7 或 0.8 系列升级时可以保留原配对。** 0.9 与 0.5 及更早版本无法直接联机。请先退出旧程序。可在 [GitHub Releases](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6) 下载完整发行包和 [SHA-256 校验清单](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/SHA256SUMS.txt)。

从 [0.5.0 历史版](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.5.0) 升级时，应用会保留名称、布局、原有设备身份和跟随偏好，生成独立的签名密钥。**第一次重连要再核对一次配对码**。只有两台电脑显示的三组码都相同、设备名也正确，才分别确认。以后会自动检查两种身份。不要把旧配置复制到另一台电脑。

</details>

### 选择语言

首次启动会跟随系统语言。中文系统使用简体中文，日文系统使用日语，其余默认英文。可以直接在引导顶部选择，也可通过 **设置 → 偏好设置 → 语言** 随时切换。选择立即生效，不会中断共享。系统授权弹窗由操作系统决定语言。

### 关闭窗口

[查看关闭选项](docs/close-window.png) · [Windows 托盘菜单](docs/tray.png)

标题栏与操作区合为一行，拖动空白处即可移动窗口。在 Mac 上，点系统绿色按钮进入全屏空间，再点一次回到原窗口。后台运行时从菜单栏箭头或「应用程序」重新打开窗口。Windows 可从系统托盘恢复窗口。Linux 上的窗口行为取决于窗口管理器。

默认每次点关闭按钮都会询问。选 **后台运行** 可以保留共享和连接。若系统没有可用托盘，窗口会最小化到任务栏。选 **退出应用** 会停止共享并断开设备。点 **取消**、对话框右上角的关闭按钮或按 Esc 都会返回原界面。

勾选 **不再询问** 后，只有选择后台运行或退出才会保存偏好。想重新选择时，打开右上角 **设置 → 关闭窗口时 → 每次询问**。关闭偏好和深色外观保存在设备配置目录的 `window-v1.json`，与配对记录分开。

[Windows 托盘右键菜单](docs/tray.png)跟随应用的深浅外观。在系统高对比度模式下，应用会保留系统菜单。Windows 托盘和 macOS 菜单栏都能打开窗口、收回键鼠、停止发送画面、停止共享和退出。

## 系统支持与限制

| 系统 | 接口 | 使用前检查 |
| --- | --- | --- |
| Windows x64 | Win32 低级输入钩子、SendInput | 普通桌面会话。权限较高的窗口、系统安全桌面和受保护的快捷键可能无法操作 |
| macOS 12+，Apple Silicon 和 Intel | Quartz Event Tap、CGEventPost | 接收端需要辅助功能权限。主机还需要输入监控权限。请为「应用程序」里的 Omni Arrow 授权后重启应用。使用各显示器的逻辑坐标 |
| Linux x64、ARM64、ARMv7 硬浮点 | XInput 2.1、XTest、X11 指针和键盘抓取 | 在 X11 图形会话中运行。系统若已占用 F11 或 F12，可能需要调整冲突快捷键 |

[0.9.6 拖动恢复和多显示器映射](docs/verification-0.9.6.zh-CN.md) · [0.9.5 Windows 输入回归](docs/verification-0.9.5.zh-CN.md)记录了权限切换、输入恢复和光标测试。

[0.9.4 画面预览回归](docs/verification-0.9.4.zh-CN.md)涵盖弹窗、失焦、最小化和窗口恢复。

[0.9.3 窗口回归](docs/verification-0.9.3.zh-CN.md)记录了旧版卡死的原因和修复后的验收方法。

[0.9.2 三机连线动效实测](docs/verification-0.9.2.zh-CN.md)对比了实时互看时的画布更新、CPU 占用和内存。

[0.9.1 键盘与画布回归](docs/verification-0.9.1.zh-CN.md)记录了丢失松键、长按、切换和连线的隔离复测。

[0.9.0 画布与单台暂停测试](docs/verification-0.9.0.zh-CN.md)覆盖了跨空隙、同侧多台和撤销操作。[0.8.7 三机键盘切换测试](docs/verification-0.8.7.zh-CN.md)记录了三种跟随模式、长按松开和 Windows 监听恢复的结果。[0.8.6 键盘回程与无线延迟测试](docs/verification-0.8.6.zh-CN.md)记录了点击收回、延迟松键和停顿后输入的结果。[0.8.5 Windows 与 Linux ARM64 双机测试](docs/verification-0.8.5.zh-CN.md)记录了三种键盘跟随方式、输入框实测和双向合成画面。[0.6.0 Windows 与 Mac 双机复测](docs/verification-0.6.0.zh-CN.md#lan-retest)涵盖键鼠切换、动态壁纸封面和实时预览。另见 [0.8.2 更新检查验收](docs/verification-0.8.2.zh-CN.md)和 [0.8.0 安装与重连验收](docs/verification-0.8.0.zh-CN.md)。不同设备的屏幕布局、输入法和快捷键仍需单独确认。

本版按物理键位传输常用键、修饰键、左右中键和双轴滚轮。Windows 键对应 macOS Command。不同键盘布局、输入法、特殊媒体键、触控板手势和游戏原始输入可能表现不同。未固定键盘时，请先松开 Ctrl、Alt、Shift、Win 等修饰键再移出主机。远端控制时，主机上可能仍有一个静止的指针。跨电脑文件拖放、视频、音频和剪贴板同步不在当前版本内。

## 网络与配置

主机仅在启用共享后监听所选私有 IPv4 地址的 **TCP 44171**。接收端向主机发起连接。网络需允许设备间通信。请勿做公网端口转发。连接失败时先确认两端版本、所选网络、访客 Wi-Fi 隔离和主机防火墙。

键鼠和预览都通过加密连接传输。每次连接都会核对设备身份，身份变化时停止连接。六位连接码只用于定位主机，首次配对仍需核对两端的三组配对码。具体实现见[安全说明](SECURITY.md#hybrid-key-agreement)和[协议设计](docs/architecture.md)。

设备设置保存在用户目录。新旧身份文件均含私钥，不能外发或跨设备同步。旧版的 `device-v1.json` 会原样保留，`device-v2.json` 存在时以它为准。语言单独保存在 `language-v1.json`。

- **Windows**　`%LOCALAPPDATA%\OmniArrow\device-v2.json`
- **macOS**　`~/Library/Application Support/OmniArrow/device-v2.json`
- **Linux**　`$XDG_CONFIG_HOME/OmniArrow/device-v2.json`，未设置时使用 `~/.config/OmniArrow/device-v2.json`。

主机点开设备选择 **移除设备**。接收端断开后可在 **设置 → 网络** 中移除信任。更换主机或重新安装后，如果同一地址的身份发生变化，先核实设备，再移除旧记录并重新配对。

遇到网络、权限、语言、屏幕或键盘问题，请查阅[常见问题与排查](docs/troubleshooting.md)。

## 从源码构建

需要 Rust stable（2024 edition）、Node.js 22.12+、npm 和目标平台的 C/C++ 构建工具。AWS-LC 构建可能还需要 CMake 和 NASM，详见[构建说明](CONTRIBUTING.md)。在仓库根目录运行以下命令。

```sh
npm ci --prefix web
npm run build --prefix web
cargo build --release --locked
```

运行 `target/release/omniarrow`，Windows 使用同名 `.exe`。用 `--config-dir PATH` 指定独立配置目录，用 `--version` 查询版本。仅在显式传入 `--no-open` 时，程序才会启动旧版回环控制台并在终端输出私有链接，请勿分享该链接。发布包已内置界面资源，无需安装 Node.js 或 Rust。

[架构与协议](docs/architecture.md) · [测试与贡献](CONTRIBUTING.md) · [安全说明](SECURITY.md) · [MIT 许可证](LICENSE)
