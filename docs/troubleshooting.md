# 排查连接问题 · Troubleshooting · トラブルシューティング

[中文](../README.zh-CN.md) · [English](../README.md) · [日本語](README.ja.md) · [Security](../SECURITY.md)

## Checksums

在 [0.8.0 发布页](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.0) 下载发行包和同版本的 `SHA256SUMS.txt`。在下载目录打开终端。

Download your package and `SHA256SUMS.txt` from the [same release](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.0). Open a terminal in the download folder.

[同じリリース](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.0) からパッケージと `SHA256SUMS.txt` を取得し、ダウンロード先で実行します。

**Windows PowerShell**

```powershell
$file = 'OmniArrow-0.8.0-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
(Get-Content -LiteralPath SHA256SUMS.txt) -contains "$hash  $file"
```

**macOS**

```sh
shasum -a 256 OmniArrow-0.8.0-macos-universal-notarized.dmg
grep -F '  OmniArrow-0.8.0-macos-universal-notarized.dmg' SHA256SUMS.txt
```

**Linux · arm64 example**

```sh
sha256sum omniarrow_0.8.0_arm64.deb
grep -F '  omniarrow_0.8.0_arm64.deb' SHA256SUMS.txt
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
| Windows 显示「发布者未知」 | 0.8.0 的 EXE 没有 Windows 代码签名。应用内的签名用于核验更新包。首次安装时请核对发布页、文件路径和上方校验值。作为主机时，仅在可信的专用网络上允许正式程序。若不确定来源，请取消。 |
| 找不到更新选项 | 0.6.1 及更早版本需要手动安装一次。之后在原生应用的「设置 → 软件更新」检查。安装前停止共享，检查应用目录的写入权限。 |
| 输入连接码后超时 | 两台都更新至 0.7。确认主机仍在等连接。停止共享后重新创建邀请，展开网络选项，选两台都能访问的网络。检查访客 Wi-Fi、VPN、客户端隔离和主机入站 TCP 44171。不要把端口转发到公网。 |
| 一台出现配对码，另一台没有 | 在另一台打开 Omni Arrow。若已超时，两台都取消后重新连接。两边的设备和三组码都能核实时才确认。 |
| 升级后要求重新配对 | 0.5 记录里没有签名公钥，首次重连需要核对。已有签名却收到变更警告时，先断开并确认是否重装或更换了电脑。核实后才从两端移除旧信任。 |
| 鼠标能过去，键盘没跟过去 | 查看键盘图标。松开按键，在目标屏幕单击。按 F11 解除固定，F12 收回键鼠。必要时加 Fn。 |
| Mac 提示权限不足 | 把正式应用放入「应用程序」。在「隐私与安全性」中确认辅助功能、局域网及主机需要的输入监控。只有实时预览需要录屏权限。完全退出后重新打开。 |
| 壁纸没显示，或实时画面停下了 | 双方核对邀请的画面类型和方向。有些动态壁纸没有静态封面。保持接收窗口可见、发送端已唤醒。重连时默认要再次确认。自动互看要求双方勾选同一类型。 |
| Linux 无法共享 | 在图形会话里检查 `echo "$XDG_SESSION_TYPE"`。需要 X11、XInput 2.1 和 XTest，原生 Wayland 与纯终端不支持。 |
| Linux 便携版打不开 | 若提示缺少 `libxkbcommon-x11.so`，请通过发行版安装 X11 的 xkbcommon 运行库。Debian 系对应 `libxkbcommon-x11-0`，安装 `.deb` 时由软件安装器处理依赖。 |
| 关闭窗口后仍连接 | 后台运行会保持共享。要结束连接，请点停止共享、断开连接或退出应用。 |

## English

| Symptom | What to check |
| --- | --- |
| Unsure where to start | The computer with the keyboard and mouse creates the invite. The other computer enters the six-character connection code. Reopen Quick start from Settings. |
| Pointer stops at an edge | Snap the screens together on the host. Cross where the edges meet, check the middle computer is online and release held keys and buttons. Press F12 to return home. |
| Windows shows “Unknown publisher” | The 0.8.0 EXE has no Windows code signature. The in-app signature verifies update packages. Check the release, executable path and checksum above. For hosting, allow the intended app only on a trusted private network. Cancel if unsure. |
| Missing updater | Install 0.8.0 manually once if you use 0.6.1 or earlier. Use Settings → Updates in the native window. Stop sharing before installing. Check write access to the app folder. |
| Connection timeout | Update both to 0.8 and create a fresh invite. Under Network choose a reachable adapter. Check guest Wi-Fi, client isolation, VPN routing and inbound TCP 44171 on the trusted host network. Keep this port off the internet. |
| Only one pairing prompt | Bring both apps to the foreground. Cancel a stale invite and retry. Confirm only after checking both devices and all three groups. |
| Upgrade or signing-key warning | Upgrading from 0.5 requires another code comparison. An unexpected change after that deserves investigation. Disconnect and verify whether the computer was replaced or reinstalled before removing trust at both ends. |
| Keyboard stayed behind | Check the keyboard icon, release the keys and left-click the destination. F11 toggles a pin. F12 brings both inputs back. You may need Fn. |
| Missing Mac permissions | Use the copy in Applications. Check Accessibility, Local Network and, for hosting, Input Monitoring. Only live previews require screen recording. Quit and relaunch. |
| Missing cover or paused previews | Check the invitation direction and image type. Some animated wallpapers lack a poster. Keep the viewer visible and sender awake. Both devices must opt into the same type to skip a new prompt. |
| Linux cannot share | Run `echo "$XDG_SESSION_TYPE"` inside the graphical session. Use X11 with XInput 2.1 and XTest. Native Wayland and headless sessions are unsupported. |
| Linux archive fails to start | For a missing `libxkbcommon-x11.so`, install the X11 xkbcommon runtime from your distribution. Debian calls it `libxkbcommon-x11-0`. A software installer resolves dependencies for the .deb. |
| Still connected after closing | Background operation maintains sharing. Choose Stop sharing, Disconnect or Quit to end the session. |

## 日本語

| 症状 | 確認すること |
| --- | --- |
| どちらがホストかわからない | キーボードとマウスがある端末で招待を作り、もう一台で 6 文字の接続コードを入力します。「設定」から使い方を再表示できます。 |
| 画面の端で止まる | ホストで画面の辺をそろえ、接する部分から移動します。間にある端末がオンラインか確認し、押しているキーやボタンを離します。F12 でホストに戻れます。 |
| Windows で「発行元不明」と表示される | 0.8.0 の EXE には Windows のコード署名がありません。アプリ内の署名は更新ファイルの検証に使います。配布元とファイルの場所、上記のハッシュ値を確認してください。ホストでの受信は信頼できるプライベートネットワークでのみ許可し、不明な場合はキャンセルしてください。 |
| 更新項目がない | 0.6.1 以前からは一度だけ 0.8.0 を手動でインストールしてください。次からはアプリの「設定 → アップデート」で確認できます。共有を停止してから更新してください。 |
| 接続がタイムアウトする | 両方を 0.8 に更新し、招待を作り直します。共通のネットワーク、ゲスト Wi-Fi、端末間通信の制限、VPN、ホスト側の TCP 44171 の受信設定を確認します。インターネットには公開しないでください。 |
| 片方だけペアリング画面が出る | 両方のアプリを手前に表示します。期限切れならキャンセルして再接続します。端末名と 3 組のコードを確認できた場合のみ承認します。 |
| 更新時の照合と署名鍵の変更 | 0.5 からの更新では再度照合します。その後に鍵が変わった場合は接続を止め、再インストールや端末の交換があったか実機を確認してから両端の登録を削除します。 |
| キーボードが移らない | アイコンを確認し、キーを離して移動先を左クリックします。F11 で固定を切り替え、F12 で手元に戻します。機種によっては Fn も押します。 |
| Mac で権限が不足する | 「アプリケーション」に入れたアプリの「アクセシビリティ」「ローカルネットワーク」と、ホストでは「入力監視」を確認し、終了して開き直します。画面収録はライブプレビューにのみ必要です。 |
| 壁紙が出ない、画面が止まる | 招待の方向と種類を確認します。動く壁紙には静止画がない場合があります。受信側のウインドウを表示し、送信側のスリープを解除します。両方で同じ種類の自動再開を許可した場合のみ、再確認を省略できます。 |
| Linux で使えない | デスクトップで `echo "$XDG_SESSION_TYPE"` を実行します。X11、XInput 2.1、XTest が必要です。Wayland や画面のない環境は対象外です。 |
| Linux のアーカイブ版が起動しない | `libxkbcommon-x11.so` がない場合は、お使いのディストリビューションで X11 用の xkbcommon ライブラリをインストールします。Debian 系では `libxkbcommon-x11-0` です。.deb はソフトウェアインストーラーで開くと依存関係も処理されます。 |
| ウインドウを閉じても接続中 | バックグラウンドでは共有が続きます。「共有を停止」、切断またはアプリの終了で接続を終えます。 |

## Privacy

问题反馈请附系统、架构、应用版本和能复现问题的操作。请勿附上配置文件、私有控制台链接、配对码、真实桌面或密钥。

Include the OS, architecture, app version and reproduction steps. Omit profiles, local console URLs, codes, desktop images and keys.

報告には OS、アーキテクチャ、アプリのバージョンと再現手順を添えてください。設定ファイル、ローカルの URL、コード、デスクトップ画像、鍵は添付しないでください。
