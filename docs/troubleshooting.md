# 排查连接问题 · Troubleshooting · トラブルシューティング

[中文](../README.zh-CN.md) · [English](../README.md) · [日本語](README.ja.md) · [Security](../SECURITY.md)

## Checksums

在 [0.8.3 发布页](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.3) 下载发行包和同版本的 `SHA256SUMS.txt`。在下载目录打开终端。

Download your package and `SHA256SUMS.txt` from the [same release](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.3). Open a terminal in the download folder.

[同じリリース](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.3) からパッケージと `SHA256SUMS.txt` を取得し、ダウンロード先で実行します。

**Windows PowerShell**

```powershell
$file = 'OmniArrow-0.8.3-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
(Get-Content -LiteralPath SHA256SUMS.txt) -contains "$hash  $file"
```

**macOS**

```sh
shasum -a 256 OmniArrow-0.8.3-macos-universal-notarized.dmg
grep -F '  OmniArrow-0.8.3-macos-universal-notarized.dmg' SHA256SUMS.txt
```

**Linux · arm64 example**

```sh
sha256sum omniarrow_0.8.3_arm64.deb
grep -F '  omniarrow_0.8.3_arm64.deb' SHA256SUMS.txt
```

Windows 应输出 `True`，Mac 和 Linux 两行摘要应完全相同。文件名不同请替换为实际下载的文件名。校验失败时请停止安装，重新核实下载来源。完整性校验无法代替发布者签名。

On Windows expect `True`. On macOS and Linux compare the two hashes. Substitute your file name if needed. If they differ, stop and check the download source. A checksum verifies the bytes only. Windows binaries have no Authenticode signature.

Windows では `True`、macOS と Linux では 2 行のハッシュ値が一致することを確認します。必要に応じてファイル名を置き換えてください。一致しない場合はインストールを中止し、配布元を確認してください。ハッシュの照合は発行元の署名とは別です。

[Microsoft · Windows code signing](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options) · [Windows Firewall](https://support.microsoft.com/en-gb/windows/security/firewall/risks-of-allowing-apps-through-windows-firewall)

## 中文

| 现象 | 处理方法 |
| --- | --- |
| 不知道哪台是主机 | 键鼠接在哪台，哪台就是主机。主机创建邀请，另一台输入六位连接码。引导可从设置重新打开。 |
| 跨不过去 | 在主机上把屏幕拖到边缘吸附。错开摆放时沿相接部分跨屏。检查中间电脑是否在线，松开按住的键和鼠标按钮。按 F12 收回键鼠。 |
| Windows 显示「发布者未知」 | 0.8.3 的 EXE 没有 Windows 代码签名。应用内的签名用于核验更新包。首次安装时请核对发布页、文件路径和上方校验值。作为主机时，仅在可信的专用网络上允许正式程序。若不确定来源，请取消。 |
| 找不到更新选项 | 0.6.1 及更早版本需要手动安装一次。之后在原生应用的「设置 → 软件更新」检查。安装前停止共享，检查应用目录的写入权限。 |
| 输入连接码后超时 | 确认主机仍在等连接。如果刚在 Windows 上允许了专用网络访问，请在另一台电脑上重试。仍不通时，检查网络选项、访客 Wi-Fi、VPN、客户端隔离和主机入站 TCP 44171。不要把端口转发到公网。 |
| 一台出现配对码，另一台没有 | 在另一台打开 Omni Arrow。若已超时，两台都取消后重新连接。两边的设备和三组码都能核实时才确认。 |
| 升级后要求重新配对 | 0.5 记录里没有签名公钥，首次重连需要核对。已有签名却收到变更警告时，先断开并确认是否重装或更换了电脑。核实后才从两端移除旧信任。 |
| 鼠标能到 Mac，点击后无法输入 | 两端更新到 0.8.3，在主机查看键盘图标。已固定时按 F11 解除，松开其他键，再单击 Mac 的可编辑文本框。若图标已在 Mac，请完成或关闭本机的授权确认页，核对「辅助功能」和输入法状态。F12 收回键鼠，部分键盘需同时按 Fn。 |
| 两边的屏幕方向不同 | 在主机拖动屏幕。0.8.3 起，两端都更新后才会同步相对位置、键鼠归属和跟随模式。接收端只显示自己和主机。 |
| Mac 提示权限不足 | 使用「应用程序」里的正式版。按[权限引导](quick-start.zh-Hans.md#mac-提示需要权限时)开启所需项目。只有实时屏幕需要录屏。 |
| 数据访问被阻止，或 Mac 暂无封面 | 在 Mac 点「权限引导 → 读取壁纸封面」。如果曾拒绝，在「系统设置 → 隐私与安全性 → 文件与文件夹」中展开 Omni Arrow，检查相应文件夹或「其他 App 的数据」，再重试。也可以保留默认图。无需完全磁盘访问权限。 |
| 壁纸没显示，或实时画面停下了 | 双方核对邀请的画面类型和方向。有些动态壁纸没有静态封面。保持接收窗口可见、发送端已唤醒。重连时默认要再次确认。自动互看要求双方勾选同一类型。 |
| Linux 无法共享 | 在图形会话里检查 `echo "$XDG_SESSION_TYPE"`。需要 X11、XInput 2.1 和 XTest，原生 Wayland 与纯终端不支持。 |
| Linux 便携版打不开 | 若提示缺少 `libxkbcommon-x11.so`，请通过发行版安装 X11 的 xkbcommon 运行库。Debian 系对应 `libxkbcommon-x11-0`，安装 `.deb` 时由软件安装器处理依赖。 |
| 关闭窗口后仍连接 | 后台运行会保持共享。要结束连接，请点停止共享、断开连接或退出应用。 |

## English

| Symptom | What to check |
| --- | --- |
| Unsure where to start | The computer with the keyboard and mouse creates the invite. The other computer enters the six-character connection code. Reopen Quick start from Settings. |
| Pointer stops at an edge | Snap the screens together on the host. Cross where the edges meet, check the middle computer is online and release held keys and buttons. Press F12 to return home. |
| Windows shows “Unknown publisher” | The 0.8.3 EXE has no Windows code signature. The in-app signature verifies update packages. Check the release, executable path and checksum above. For hosting, allow the intended app only on a trusted private network. Cancel if unsure. |
| Missing updater | Install 0.8.3 manually once if you use 0.6.1 or earlier. Use Settings → Updates in the native window. Stop sharing before installing. Check write access to the app folder. |
| Connection timeout | After accepting a Windows private network prompt on the host, retry on the receiver. Check that the invitation is active, the adapter is reachable and inbound TCP 44171 is available on the trusted network. Guest Wi-Fi, network isolation and VPN routing can prevent connections. Keep this port off the internet. |
| Only one pairing prompt | Bring both apps to the foreground. Cancel a stale invite and retry. Confirm only after checking both devices and all three groups. |
| Upgrade or signing-key warning | Upgrading from 0.5 requires another code comparison. An unexpected change after that deserves investigation. Disconnect and verify whether the computer was replaced or reinstalled before removing trust at both ends. |
| The pointer reaches the Mac but typing does not | Check the keyboard icon on the host. If pinned, press F11. Release all keys and click an editable field on the Mac. If the icon is on the Mac, finish or dismiss local consent dialogs and check Accessibility and the active input method. F12 brings both inputs home. Some keyboards require Fn. |
| The screens appear in different positions | Move them on the host. Update both computers to 0.8.3 or later to sync position, input targets and follow mode. Each receiver sees itself and the host. |
| Missing Mac permissions | Use the copy in Applications and the [permission guide](quick-start.en.md#when-macos-needs-permission). Only live previews require screen recording. |
| Data access blocked or no Mac wallpaper | On the Mac, select Permission guide → Read wallpaper cover. If you declined before, expand Omni Arrow under System Settings → Privacy & Security → Files and Folders. Check the matching folder or other apps’ data. Retry or keep the default art. Full Disk Access is unnecessary. |
| Missing cover or paused previews | Check the invitation direction and image type. Some animated wallpapers lack a poster. Keep the viewer visible and sender awake. Both devices must opt into the same type to skip a new prompt. |
| Linux cannot share | Run `echo "$XDG_SESSION_TYPE"` inside the graphical session. Use X11 with XInput 2.1 and XTest. Native Wayland and headless sessions are unsupported. |
| Linux archive fails to start | For a missing `libxkbcommon-x11.so`, install the X11 xkbcommon runtime from your distribution. Debian calls it `libxkbcommon-x11-0`. A software installer resolves dependencies for the .deb. |
| Still connected after closing | Background operation maintains sharing. Choose Stop sharing, Disconnect or Quit to end the session. |

## 日本語

| 症状 | 確認すること |
| --- | --- |
| どちらがホストかわからない | キーボードとマウスがある端末で招待を作り、もう一台で 6 文字の接続コードを入力します。「設定」から使い方を再表示できます。 |
| 画面の端で止まる | ホストで画面の辺をそろえ、接する部分から移動します。間にある端末がオンラインか確認し、押しているキーやボタンを離します。F12 でホストに戻れます。 |
| Windows で「発行元不明」と表示される | 0.8.3 の EXE には Windows のコード署名がありません。アプリ内の署名は更新ファイルの検証に使います。配布元とファイルの場所、上記のハッシュ値を確認してください。ホストでの受信は信頼できるプライベートネットワークでのみ許可し、不明な場合はキャンセルしてください。 |
| 更新項目がない | 0.6.1 以前からは一度だけ 0.8.3 を手動でインストールしてください。次からはアプリの「設定 → アップデート」で確認できます。共有を停止してから更新してください。 |
| 接続がタイムアウトする | Windows 側でプライベートネットワークへのアクセスを許可した直後なら、招待が有効な間にもう一度試します。ネットワーク、ゲスト Wi-Fi、端末間通信の制限、VPN、ホストの TCP 44171 の受信設定を確認します。インターネットには公開しないでください。 |
| 片方だけペアリング画面が出る | 両方のアプリを手前に表示します。期限切れならキャンセルして再接続します。端末名と 3 組のコードを確認できた場合のみ承認します。 |
| 更新時の照合と署名鍵の変更 | 0.5 からの更新では再度照合します。その後に鍵が変わった場合は接続を止め、再インストールや端末の交換があったか実機を確認してから両端の登録を削除します。 |
| Mac にポインタが移っても入力できない | ホストのキーボードアイコンを確認します。固定中なら F11 で解除し、キーを離して Mac の入力欄をクリックします。アイコンが Mac にあれば、Mac 上の許可画面を閉じて「アクセシビリティ」と入力ソースを確認します。F12 で手元に戻ります。機種によっては Fn も押します。 |
| 2 台の配置が違う | 両方を 0.8.3 以降に更新し、ホストで画面を動かします。受信側には自分とホストの位置関係、操作先、追従モードが表示されます。 |
| Mac で権限が不足する | 「アプリケーション」に入れたアプリで[権限の設定](quick-start.ja.md#mac-でアクセス許可を求められたら)を確認します。画面収録はライブプレビューにのみ必要です。 |
| データへのアクセスが拒否される、壁紙が表示されない | Mac で「権限の設定 → 壁紙を読み込む」を選びます。以前拒否した場合は「システム設定 → プライバシーとセキュリティ → ファイルとフォルダ」の Omni Arrow で該当項目を確認して再試行します。標準の画像も選べます。フルディスクアクセスは不要です。 |
| 壁紙が出ない、画面が止まる | 招待の方向と種類を確認します。動く壁紙には静止画がない場合があります。受信側のウインドウを表示し、送信側のスリープを解除します。両方で同じ種類の自動再開を許可した場合のみ、再確認を省略できます。 |
| Linux で使えない | デスクトップで `echo "$XDG_SESSION_TYPE"` を実行します。X11、XInput 2.1、XTest が必要です。Wayland や画面のない環境は対象外です。 |
| Linux のアーカイブ版が起動しない | `libxkbcommon-x11.so` がない場合は、お使いのディストリビューションで X11 用の xkbcommon ライブラリをインストールします。Debian 系では `libxkbcommon-x11-0` です。.deb はソフトウェアインストーラーで開くと依存関係も処理されます。 |
| ウインドウを閉じても接続中 | バックグラウンドでは共有が続きます。「共有を停止」、切断またはアプリの終了で接続を終えます。 |

## Privacy

问题反馈请附系统、架构、应用版本和能复现问题的操作。请勿附上配置文件、私有控制台链接、配对码、真实桌面或密钥。

Include the OS, architecture, app version and reproduction steps. Omit profiles, local console URLs, codes, desktop images and keys.

報告には OS、アーキテクチャ、アプリのバージョンと再現手順を添えてください。設定ファイル、ローカルの URL、コード、デスクトップ画像、鍵は添付しないでください。
