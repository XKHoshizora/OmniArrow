# Windows · Omni Arrow 0.9

[English](#english) · [简体中文](#简体中文) · [日本語](#日本語)

[Windows x64 Setup](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.4/OmniArrow-0.9.4-windows-x64-setup.exe) · [Portable ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.4/OmniArrow-0.9.4-windows-x64.zip) · [SHA256SUMS.txt](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.4/SHA256SUMS.txt)

## English

Use **Setup** for everyday use. Use the **ZIP** to run directly from a writable folder. Both contain the same program. Both read the current Windows account’s profile from `%LOCALAPPDATA%\OmniArrow`. Moving an executable does not move your device identity.

1. Quit any running copy from its tray menu. Check the download against the [published hashes](troubleshooting.md). Windows may show “Unknown publisher” because the Windows files do not have an Authenticode signature.
2. Setup displays the full path. **Change** opens the Windows folder picker. Select a writable local parent, such as `D:\Apps`. Check that the destination reads `D:\Apps\Omni Arrow`. If the folder already ends in `Omni Arrow`, it is used directly. For a first install it must be empty or new. Click the path to copy it or the curved arrow to restore the default.
3. Setup adds a Start menu shortcut for this user. A desktop shortcut and background launch on sign-in are optional. No Windows service is installed. To start sharing after login, enable both the startup item and **Resume sharing when Omni Arrow opens**. The latter is off by default and requires a previous verified connection.
4. Use **Settings → Updates** to update the current copy. Run setup again to change shortcuts or repair the installed copy. To change drives later, uninstall from Windows **Settings → Apps → Installed apps** and install again. Quit the portable copy before switching to setup. It will not be removed or converted by updating in place.

Uninstall preserves preferences, pairings, the layout and saved preview choices. Before handing over your PC, end previews, revoke recurring access in **Settings → Devices** and forget the other devices. Never send anyone the profile folder. To remove a portable copy, quit it and remove only the extracted files.

## 简体中文

日常使用建议下载 **安装版**。如果只想解压后直接运行，就选 **便携 ZIP**。两版包含相同的程序，共用当前 Windows 账户下的 `%LOCALAPPDATA%\OmniArrow` 配置。移动程序不会带走设备身份。

1. 先从托盘退出旧程序，按[校验说明](troubleshooting.md)核对下载文件。Windows 版本尚未做 Authenticode 签名，系统可能显示“发布者未知”。
2. 安装页会显示完整路径。点 **更改**，选择本地可写文件夹，例如 `D:\Apps`。确认最终路径是 `D:\Apps\Omni Arrow`。选中的目录已经叫 `Omni Arrow` 时不会再套一层。首次安装请使用新目录或空目录。点路径可以复制，点回转箭头可还原默认位置。
3. 安装版会添加当前用户的开始菜单项。桌面快捷方式和登录后后台启动都可选，不安装系统服务。若希望登录后恢复共享，先完成一次配对，再在两台设备分别开启 **启动应用时恢复上次共享**。登录启动和恢复连接是独立选项。
4. 用 **设置 → 软件更新** 更新当前副本。再次运行安装程序可以修改选项或修复。若要迁移到其他盘，从 Windows **设置 → 应用 → 已安装的应用** 卸载，再安装到新位置。从便携版切换时先退出旧程序。应用内更新会保持便携版，安装程序也不会删除你解压的副本。

卸载保留偏好、配对、布局和已保存的画面选择。电脑交给别人前，请结束互看，在 **设置 → 设备与连接** 撤销自动互看并移除已配对设备。不要把配置目录发给别人。移除便携版只需退出后删除解压出来的程序文件。

## 日本語

普段使うパソコンでは **インストーラー版** を、展開してすぐ使う場合は **ポータブル ZIP** を選びます。どちらも同じプログラムを使用し、設定は Windows のユーザーごとに `%LOCALAPPDATA%\OmniArrow` に保存されます。プログラムを移動しても端末の識別情報は移動しません。

1. 通知領域から旧版を終了し、[検証手順](troubleshooting.md)に沿ってファイルを確認します。Windows 版には Authenticode 署名がないため、「発行元不明」と表示されることがあります。
2. インストール先はフルパスで表示されます。「変更」で、書き込み可能なローカルフォルダーを選びます。たとえば `D:\Apps` を選ぶと `D:\Apps\Omni Arrow` に入ります。最後のフォルダーがすでに `Omni Arrow` の場合はそのまま使います。初回は新規または空のフォルダーを指定してください。パスをクリックするとコピーでき、矢印で既定の場所に戻せます。
3. スタートメニューにショートカットが追加されます。デスクトップのショートカットとサインイン時の起動は任意です。Windows サービスは追加しません。起動時に共有も再開したい場合は、ペアリング後に両端末で「起動時に前回の共有を再開」をオンにします。
4. 「設定」→「アップデート」で現在の場所のまま更新できます。修復やオプション変更はインストーラーを再実行します。移動する場合は Windows の「設定」→「アプリ」→「インストールされているアプリ」からアンインストールした後、新しい場所にインストールします。ポータブル版から移行する前にアプリを終了してください。アプリ内更新後もポータブル版はそのまま残ります。

アンインストール後も設定、ペアリング、配置、プレビューの選択内容が残ります。パソコンを譲渡する前に相互表示を終了し、「設定 → デバイス」で自動再開を解除してから端末の登録を削除してください。設定フォルダーを他人に送らないでください。ポータブル版の削除は、アプリを終了して展開したファイルだけを削除します。
