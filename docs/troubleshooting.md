# 排查连接问题 · Troubleshooting · トラブルシューティング

[中文](../README.zh-CN.md) · [English](../README.md) · [日本語](README.ja.md) · [Security](../SECURITY.md)

## Checksums

在 [0.9.6 发布页](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6) 下载发行包和同版本的 `SHA256SUMS.txt`。在下载目录打开终端。

Download your package and `SHA256SUMS.txt` from the [same release](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6). Open a terminal in the download folder.

[同じリリース](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6) からパッケージと `SHA256SUMS.txt` を取得し、ダウンロード先で実行します。

**Windows PowerShell**

```powershell
$file = 'OmniArrow-0.9.6-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
(Get-Content -LiteralPath SHA256SUMS.txt) -contains "$hash  $file"
```

**macOS**

```sh
shasum -a 256 OmniArrow-0.9.6-macos-universal-notarized.dmg
grep -F '  OmniArrow-0.9.6-macos-universal-notarized.dmg' SHA256SUMS.txt
```

**Linux · arm64 example**

```sh
sha256sum omniarrow_0.9.6_arm64.deb
grep -F '  omniarrow_0.9.6_arm64.deb' SHA256SUMS.txt
```

Windows 应输出 `True`，Mac 和 Linux 两行摘要应完全相同。文件名不同请替换为实际下载的文件名。校验失败时请停止安装，重新核实下载来源。完整性校验无法代替发布者签名。

On Windows expect `True`. On macOS and Linux compare the two hashes. Substitute your file name if needed. If they differ, stop and check the download source. A checksum verifies the bytes only. Windows binaries have no Authenticode signature.

Windows では `True`、macOS と Linux では 2 行のハッシュ値が一致することを確認します。必要に応じてファイル名を置き換えてください。一致しない場合はインストールを中止し、配布元を確認してください。ハッシュの照合は発行元の署名とは別です。

[Microsoft · Windows code signing](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options) · [Windows Firewall](https://support.microsoft.com/en-gb/windows/security/firewall/risks-of-allowing-apps-through-windows-firewall)

## 中文

| 现象 | 处理方法 |
| --- | --- |
| 打开设置或关闭确认时画面消失 | 将查看画面的电脑更新到 0.9.6。窗口最小化或进入后台会暂停接收，恢复后会重新获取画面。若仍未恢复，检查对方是否已锁屏或停止发送。 |
| 最小化或缩放后未响应 | 0.9.1 和 0.9.2 在画布空间不足时可能卡死，后台共享仍可能运行。请保存工作，停止共享后更新到 0.9.6。若旧版窗口无法操作，退出该实例后在原位置安装新版，无需清空配置。 |
| 不知道哪台是主机 | 键鼠接在哪台，哪台就是主机。主机创建邀请，另一台输入六位连接码。引导可从设置重新打开。 |
| 跨不过去 | 在主机按 **F** 显示全部，沿蓝线对应的边段跨屏。如果卡片有「恢复」，请先点它。检查设备是否在线，松开按键和鼠标按钮。屏幕拉开也可跨越，按 **F12** 收回键鼠。 |
| 只有 Windows 管理员窗口在前台时跨不过去 | 在主机选 **设置 → 偏好设置 → 增强兼容模式 → 本次开启**，仅在核对应用路径后确认。也可以按 **Alt + Tab** 切回普通窗口，向内移动鼠标后再试。无需重新配对。 |
| Windows 显示「发布者未知」 | 0.9.6 的 EXE 没有 Windows 代码签名。应用内的签名用于核验更新包。首次安装时请核对发布页、文件路径和上方校验值。作为主机时，仅在可信的专用网络上允许正式程序。若不确定来源，请取消。 |
| 找不到更新选项 | 0.6.1 及更早版本需要手动安装一次。之后在原生应用的「设置 → 软件更新」检查。安装前停止共享，检查应用目录的写入权限。 |
| 输入连接码后超时 | 确认主机仍在等连接。如果刚在 Windows 上允许了专用网络访问，请在另一台电脑上重试。仍不通时，检查网络选项、访客 Wi-Fi、VPN、客户端隔离和主机入站 TCP 44171。不要把端口转发到公网。 |
| 一台出现配对码，另一台没有 | 在另一台打开 Omni Arrow。若已超时，两台都取消后重新连接。两边的设备和三组码都能核实时才确认。 |
| 升级后要求重新配对 | 0.5 记录里没有签名公钥，首次重连需要核对。已有签名却收到变更警告时，先断开并确认是否重装或更换了电脑。核实后才从两端移除旧信任。 |
| 收回鼠标后，第一次点击没反应，或跨不过去 | 松开鼠标按钮，按 F12 收回，再单击。将主机更新到 0.9.6，避免漏掉上次松开后挡住下次点击。 |
| 两块显示器高低错开，跨屏落点偏了 | 两端都更新到 0.9.6，在系统显示设置中排列同一台电脑的显示器。沿相邻电脑方向的最外侧边缘移出。插拔后若指针回到主机，等系统完成调整，再移过去。 |
| 键盘图标在对方，文字却出现在 Windows，或对方持续重复输入 | 先松开按键，暂停输入。按 **F12**，无反应时用鼠标打开 Windows 托盘菜单收回键鼠或停止共享。确认两边的输入框，重新跨屏再单击。主机和接收端都升级到 0.9.6，接收端才能在主机不再确认长按时自行松键。若某个键刚被收回，松开后重新按一次。 |
| 鼠标已回来，键盘还在另一台电脑 | 按 **F12** 立即收回键鼠。0.8.6 起，键盘未固定时，在主机左键单击也能收回键盘。若刚才有键一直按着，松开后再按。 |
| 停顿后第一个字慢 | 直接看接收端的显示器。预览每秒最多刷新一次。若接收端也慢，先升级主机。长时间空闲后 Wi-Fi 仍可能需要唤醒，可以接入有线网络作对照。 |
| 鼠标能到 Mac，点击后无法输入 | 两端更新到 0.9.6，在主机查看键盘图标。已固定时按 F11 解除，松开其他键，再单击 Mac 的可编辑文本框。若图标已在 Mac，请完成或关闭本机的授权确认页，核对「辅助功能」和输入法状态。F12 收回键鼠，部分键盘需同时按 Fn。 |
| 两边的屏幕方向不同 | 在主机拖动屏幕。0.8.3 起，两端都更新后才会同步相对位置、键鼠归属和跟随模式。接收端只显示自己和主机。 |
| Mac 提示权限不足 | 使用「应用程序」里的正式版。按[权限引导](quick-start.zh-Hans.md#mac-提示需要权限时)开启所需项目。只有实时屏幕需要录屏。 |
| 数据访问被阻止，或 Mac 暂无封面 | 在 Mac 打开「权限引导 → 选择图片或视频…」，预览自己选的本地文件，核对发送对象再确认。如需自动读取，检查「隐私与安全性 → 文件与文件夹」。没有对应选项时可用导出副本或默认图，无需完全磁盘访问权限。 |
| 壁纸没显示，或实时画面停下了 | 双方核对邀请的画面类型和方向。有些动态壁纸没有静态封面。保持接收窗口可见、发送端已唤醒。重连时默认要再次确认。自动互看要求双方勾选同一类型。 |
| Linux 无法共享 | 在图形会话里检查 `echo "$XDG_SESSION_TYPE"`。需要 X11、XInput 2.1 和 XTest，原生 Wayland 与纯终端不支持。 |
| 鼠标已到 Linux，点击后键盘还在本机 | 主机和 Linux 都更新到 0.9.6。若主机显示键盘已固定，按 F11 解除。松开所有键，在 Linux 的输入框中单击。若主机键盘图标已经移到 Linux，请检查输入框焦点、输入法和是否还有待确认的本机弹窗。F12 可收回键鼠。 |
| Linux 看得到主机，主机只看到「对方发送暂停」 | 在 Linux 上解锁并唤醒显示器，保持画面窗口可见。在本机 X11 图形桌面启动应用。若桌面服务无法确认该会话已解锁，预览会暂停，键鼠连接仍可用。无需关闭锁屏或授予管理员权限。 |
| Linux 便携版打不开 | 若提示缺少 `libxkbcommon-x11.so`，请通过发行版安装 X11 的 xkbcommon 运行库。Debian 系对应 `libxkbcommon-x11-0`，安装 `.deb` 时由软件安装器处理依赖。 |
| 主机停止后仍显示等待 | 键鼠和画面传输已停止。两端使用 0.9.6，主机重新启动共享后，已验证的接收端会默认连回。点「取消重连」可让本机保持断开。主机地址改变后请手动选择。 |
| 关闭窗口后仍连接或 Mac 的 Dock 图标消失 | 后台运行保留连接。从菜单栏打开窗口即可恢复图标。若要断开，请在主机停止共享，或在接收端断开连接。 |

## English

| Symptom | What to check |
| --- | --- |
| Previews disappear behind dialogs | Update the viewer to 0.9.6. Restore a minimized or hidden window to resume incoming previews. If a preview stays blank, check whether the sender locked the screen or stopped sharing. |
| Window freezes when minimized or resized | In 0.9.1 and 0.9.2 a very small canvas can stall the window while sharing continues. Save your work, stop sharing and update to 0.9.6. If the old window is stuck, close that instance and install in the same location. Keep your profile. |
| Unsure where to start | The computer with the keyboard and mouse creates the invite. The other computer enters the six-character connection code. Reopen Quick start from Settings. |
| Pointer stops at an edge | Press **F** on the host and follow the blue line to the right section of the edge. Click **Resume** if shown. Release held keys and buttons. Gaps are fine. Press **F12** to return home. |
| Crossing fails only when a Windows app is running as administrator in the foreground | Select **Settings → Preferences → Enhanced compatibility → Enable once** on the host. Check the path before approving. Or press **Alt + Tab**, move the pointer inward and try the edge from a regular window. Keep the pairing. |
| Windows shows “Unknown publisher” | The 0.9.6 EXE has no Windows code signature. The in-app signature verifies update packages. Check the release, executable path and checksum above. For hosting, allow the intended app only on a trusted private network. Cancel if unsure. |
| Missing updater | Install 0.9.6 manually once if you use 0.6.1 or earlier. Use Settings → Updates in the native window. Stop sharing before installing. Check write access to the app folder. |
| Connection timeout | After accepting a Windows private network prompt on the host, retry on the receiver. Check that the invitation is active, the adapter is reachable and inbound TCP 44171 is available on the trusted network. Guest Wi-Fi, network isolation and VPN routing can prevent connections. Keep this port off the internet. |
| Only one pairing prompt | Bring both apps to the foreground. Cancel a stale invite and retry. Confirm only after checking both devices and all three groups. |
| Upgrade or signing-key warning | Upgrading from 0.5 requires another code comparison. An unexpected change after that deserves investigation. Disconnect and verify whether the computer was replaced or reinstalled before removing trust at both ends. |
| First click lost after reclaiming the mouse | Release the mouse buttons and press F12. Upgrade the host to 0.9.6 so a missed release cannot consume the next click. |
| Pointer lands too high or too low on staggered monitors | Update both ends to 0.9.6. Arrange the monitors in system display settings. Cross at the outermost edge facing the next computer. After a display change, move back across when the layout settles. |
| The keyboard icon moved, but Windows gets the text or a receiver keeps repeating | Release the keys and stop typing. Press **F12**. If it does not respond, use the Windows tray menu to reclaim input or stop sharing. Check both text fields before crossing again. Update both ends to 0.9.6 so the receiver can release held keys if the Windows host stops confirming them. Release and press an interrupted key again. |
| The pointer is back but typing still goes to another computer | Press **F12** to reclaim both inputs. From 0.8.6, a left click on the host also brings back an unpinned keyboard. Release any held key before pressing it again. |
| First character delayed after a pause | Check the receiving computer’s own display. Previews refresh at most once per second. If typing there is slow too, update the host first. Wi-Fi may still need to wake after a long pause. Compare with a wired connection if possible. |
| The pointer reaches the Mac but typing does not | Check the keyboard icon on the host. If pinned, press F11. Release all keys and click an editable field on the Mac. If the icon is on the Mac, finish or dismiss local consent dialogs and check Accessibility and the active input method. F12 brings both inputs home. Some keyboards require Fn. |
| The screens appear in different positions | Move them on the host. Update both computers to 0.8.3 or later to sync position, input targets and follow mode. Each receiver sees itself and the host. |
| Missing Mac permissions | Use the copy in Applications and the [permission guide](quick-start.en.md#when-macos-needs-permission). Only live previews require screen recording. |
| Data access blocked or no Mac wallpaper | On the Mac, open Permission guide and choose a local image or video. Review the still and its destination. For automatic reading, check Privacy & Security → Files and Folders. If there is no matching option, choose an exported copy or keep the default art. Full Disk Access is unnecessary. |
| Missing cover or paused previews | Check the invitation direction and image type. Some animated wallpapers lack a poster. Keep the viewer visible and sender awake. Both devices must opt into the same type to skip a new prompt. |
| Linux cannot share | Run `echo "$XDG_SESSION_TYPE"` inside the graphical session. Use X11 with XInput 2.1 and XTest. Native Wayland and headless sessions are unsupported. |
| The pointer reaches Linux but the keyboard stays on the host | Update both computers to 0.9.6. If pinned, press F11 on the host. Release all keys and click an editable field on Linux. If the keyboard icon already moved, check focus, the input method and local consent dialogs. Press F12 to bring both inputs home. |
| Linux can see the host but the host reports a paused preview | Wake and unlock the Linux computer. Run Omni Arrow in the local X11 desktop session and keep the viewing window visible. If the desktop cannot confirm the session is unlocked, preview pauses independently of input. Leave screen locking enabled and use your normal account. |
| Linux archive fails to start | For a missing `libxkbcommon-x11.so`, install the X11 xkbcommon runtime from your distribution. Debian calls it `libxkbcommon-x11-0`. A software installer resolves dependencies for the .deb. |
| Receiver waiting after a stop | Input and preview traffic has stopped. With 0.9.6 on both devices, the receiver normally rejoins when the host starts sharing. Cancel retry keeps it disconnected. Select a new host address manually if it changed. |
| Still connected after closing or missing Mac Dock icon | Background mode keeps the link active. Open Omni Arrow from the menu bar to restore the icon. To disconnect, stop sharing on the host or disconnect on the receiver. |

## 日本語

| 症状 | 確認すること |
| --- | --- |
| 設定や終了確認を開くと画像が消える | 受信側を 0.9.6 に更新してください。最小化やバックグラウンド実行で受信が一時停止した場合は、ウインドウを開くと再開します。画像が戻らない場合は、送信側がロック中か、送信を停止していないか確認してください。 |
| 最小化やサイズ変更後に応答しない | 0.9.1 と 0.9.2 では表示領域が小さくなると画面が固まることがあります。共有は続いている場合があります。作業を保存し、共有を停止して 0.9.6 に更新してください。操作できない場合はそのアプリを終了し、設定を残して同じ場所にインストールします。 |
| どちらがホストかわからない | キーボードとマウスがある端末で招待を作り、もう一台で 6 文字の接続コードを入力します。「設定」から使い方を再表示できます。 |
| 画面の端で止まる | ホストで **F** を押し、青い線の位置から移動します。相手の端末に「再開」があればクリックします。キーとマウスボタンを離してください。空白の幅は移動に影響しません。**F12** でホストに戻ります。 |
| Windows で管理者権限のウィンドウを操作中に限り、画面の端で止まる | ホストで **設定 → 一般設定 → 互換性の強化 → 今回のみ有効** を選び、パスを確認して許可します。**Alt + Tab** で通常のウィンドウに戻し、ポインターを少し内側に戻してから再度移動することもできます。再ペアリングは不要です。 |
| Windows で「発行元不明」と表示される | 0.9.6 の EXE には Windows のコード署名がありません。アプリ内の署名は更新ファイルの検証に使います。配布元とファイルの場所、上記のハッシュ値を確認してください。ホストでの受信は信頼できるプライベートネットワークでのみ許可し、不明な場合はキャンセルしてください。 |
| 更新項目がない | 0.6.1 以前からは一度だけ 0.9.6 を手動でインストールしてください。次からはアプリの「設定 → アップデート」で確認できます。共有を停止してから更新してください。 |
| 接続がタイムアウトする | Windows 側でプライベートネットワークへのアクセスを許可した直後なら、招待が有効な間にもう一度試します。ネットワーク、ゲスト Wi-Fi、端末間通信の制限、VPN、ホストの TCP 44171 の受信設定を確認します。インターネットには公開しないでください。 |
| 片方だけペアリング画面が出る | 両方のアプリを手前に表示します。期限切れならキャンセルして再接続します。端末名と 3 組のコードを確認できた場合のみ承認します。 |
| 更新時の照合と署名鍵の変更 | 0.5 からの更新では再度照合します。その後に鍵が変わった場合は接続を止め、再インストールや端末の交換があったか実機を確認してから両端の登録を削除します。 |
| Mac にポインタが移っても入力できない | ホストのキーボードアイコンを確認します。固定中なら F11 で解除し、キーを離して Mac の入力欄をクリックします。アイコンが Mac にあれば、Mac 上の許可画面を閉じて「アクセシビリティ」と入力ソースを確認します。F12 で手元に戻ります。機種によっては Fn も押します。 |
| 2 台の配置が違う | 両方を 0.8.3 以降に更新し、ホストで画面を動かします。受信側には自分とホストの位置関係、操作先、追従モードが表示されます。 |
| Mac で権限が不足する | 「アプリケーション」に入れたアプリで[権限の設定](quick-start.ja.md#mac-でアクセス許可を求められたら)を確認します。画面収録はライブプレビューにのみ必要です。 |
| データへのアクセスが拒否される、壁紙が表示されない | Mac の「権限の設定」で「画像または動画を選択…」を押し、静止画と送信先を確認します。自動読み込みには「プライバシーとセキュリティ → ファイルとフォルダ」を確認してください。該当項目がない場合は書き出したコピーか標準画像を使えます。フルディスクアクセスは不要です。 |
| 壁紙が出ない、画面が止まる | 招待の方向と種類を確認します。動く壁紙には静止画がない場合があります。受信側のウインドウを表示し、送信側のスリープを解除します。両方で同じ種類の自動再開を許可した場合のみ、再確認を省略できます。 |
| Linux で使えない | デスクトップで `echo "$XDG_SESSION_TYPE"` を実行します。X11、XInput 2.1、XTest が必要です。Wayland や画面のない環境は対象外です。 |
| 操作を戻した直後のクリックが効かない | マウスのボタンを離して F12 を押します。ホストを 0.9.6 に更新すると、ボタンを離した通知が届かなくても、次のクリックが有効になります。 |
| 高さの違うモニターでポインタの位置がずれる | 双方を 0.9.6 に更新し、OS の設定でモニターを並べます。隣の端末に面したいちばん外側の端から移動してください。 |
| キーボードの表示が切り替わっても Windows に入力される、または受信側で入力が繰り返される | キーを離して入力を止め、**F12** を押します。反応しない場合は Windows の通知領域から操作をホストに戻すか、共有を停止します。両方の入力欄を確認してから再度画面を移動してください。両方の端末を 0.9.6 に更新すると、Windows ホストから長押しの確認が届かなくなったときに受信側がキーを離した状態に戻します。 |
| ポインタを戻しても入力先が戻らない | **F12** でマウスとキーボードをホストに戻せます。0.8.6 以降は入力先を固定していなければ、ホストで左クリックしても戻せます。押したままのキーは一度離してから押し直してください。 |
| 少し休むと最初の文字が遅れる | プレビューの更新は最大で毎秒 1 回です。受信側の実際の画面でも遅い場合は、まずホストを更新してください。長い休止後は Wi-Fi の復帰に時間がかかることがあります。可能なら有線接続でもお試しください。 |
| ポインタが Linux に移ってもキーボードがホスト側に残る | 両方を 0.9.6 に更新します。固定中の場合はホストで F11 を押して解除し、すべてのキーを離して Linux の入力欄をクリックします。キーボードのアイコンが Linux にある場合はフォーカス、入力メソッド、確認画面を調べます。F12 で手元に戻せます。 |
| Linux からホストは見えるのに、逆方向のプレビューが一時停止する | Linux 側をスリープから復帰させ、ロックを解除します。ローカルの X11 デスクトップから起動し、表示側のウインドウを開いてください。ロック解除を確認できない間は、プレビューだけが停止します。画面ロックの無効化や管理者権限は不要です。 |
| Linux のアーカイブ版が起動しない | `libxkbcommon-x11.so` がない場合は、お使いのディストリビューションで X11 用の xkbcommon ライブラリをインストールします。Debian 系では `libxkbcommon-x11-0` です。.deb はソフトウェアインストーラーで開くと依存関係も処理されます。 |
| ホストで停止した後も待機中 | 入力と画像の転送は停止中です。両方が 0.9.6 なら共有再開時に自動で再接続します。「再接続を中止」を押すと切断したままになります。ホストのアドレスが変わった場合は手動で選び直します。 |
| 閉じても接続中、Mac の Dock にアイコンがない | バックグラウンドでも接続は続きます。メニューバーから開くとアイコンが戻ります。接続を終えるには、ホストで共有を停止するか受信側で切断します。 |

## Privacy

问题反馈请附系统、架构、应用版本和能复现问题的操作。请勿附上配置文件、私有控制台链接、配对码、真实桌面或密钥。

Include the OS, architecture, app version and reproduction steps. Omit profiles, local console URLs, codes, desktop images and keys.

報告には OS、アーキテクチャ、アプリのバージョンと再現手順を添えてください。設定ファイル、ローカルの URL、コード、デスクトップ画像、鍵は添付しないでください。
