# 在 Mac 上为 Omni Arrow 签名和公证

本指南适用于从项目主页或 GitHub 直接下载的 Mac 应用。开发者在自己的 Mac 上完成签名和公证。使用者打开正式 DMG 后，把 Omni Arrow 拖到「应用程序」即可，无需运行这些命令。

## 1. 先检查 Mac 上的签名身份

确认你的 Apple Developer Program 会员有效。使用已安装近期版本 Xcode 的 Mac，首次打开 Xcode 完成必要组件安装，并确认能运行 Python 3.11 或更高版本。应用签名和 ZIP 公证只使用 Python 标准库。第 5 步制作磁盘映像时会在独立环境中安装两个构建依赖。整个过程都无需重新编译 Rust 项目。

解压签名工具包，保留里面的应用 ZIP、校验清单和脚本。只使用自己构建或从可信渠道获取的程序。随包的校验清单用于核对文件一致性。签名前，请在 Mac 的终端进入工具包目录，运行以下命令。

```sh
python3 release_macos.py check
```

这是默认操作。它会检查校验值、应用标识 `org.omniarrow.desktop`、双架构、原始应用签名、开发工具和本机有效的签名身份。它不会签名、提交公证或发布文件。若提示找到了可用身份，跳到第 3 步。

## 2. 仅在缺少签名身份时配置

在 Mac 上打开 **Xcode → Settings → Apple Accounts**。部分版本的选项名为 **Accounts**。登录自己的 Apple 账户，选择对应团队，进入 **Manage Certificates**。

- 如果已有 **Developer ID Application**，先在「钥匙串访问」的「我的证书」中确认它可以展开看到配套私钥。若私钥留在另一台 Mac，可直接在那台 Mac 上签名。不要为了测试而撤销已有证书。
- 如果没有证书，由账户持有人点击 **＋ → Developer ID Application** 创建，完成后重新执行 `check`。若是组织成员，请让账户持有人安排团队签名。可参考 [Apple 的 Developer ID 证书说明](https://developer.apple.com/cn/help/account/certificates/create-developer-id-certificates)。
- 如果有多个签名身份，可以在本机执行 `security find-identity -v -p codesigning`，将目标身份的 40 位指纹通过 `--identity` 参数传给脚本。脚本仅接受 Developer ID Application。检查和公证时均指定同一个指纹。

请确认签名身份属于你要用于分发的个人或组织。用户可以在应用签名中看到开发者身份。不要把密码、私钥、验证码、证书导出文件或 API 密钥发到聊天中，也不要提交到仓库。

## 3. 为本机钥匙串配置公证凭据

如果已有 `notarytool` 钥匙串配置，可直接使用第 4 步，并在两条公证命令后加 `--profile 现有配置名`。首次使用可到 [Apple 账户](https://account.apple.com/) 生成 [App 专用密码](https://support.apple.com/zh-cn/102654)。团队 ID 可在 [Apple Developer 账户](https://developer.apple.com/account/) 的会员信息里查看。

**用本机助手配置**。双击工具包里的 `Setup-OmniArrow.command`，或在终端运行 `python3 Setup-OmniArrow.command`。助手从本机有效的 Developer ID Application 签名身份识别唯一的团队，检查已有配置，再由 Apple 工具提示输入 App 专用密码。仅在自己的 Mac 上完成此步。若系统阻止运行，请先核实脚本来源，不要关闭系统保护。配置成功后直接进入第 4 步。

**也可手动配置**。若本机有多个团队，或所在组织要求使用其他配置，请选择正确的团队。

在 Mac 终端将两个占位符换成你本人的信息。输入命令后，在 Apple 工具的交互提示中输入 App 专用密码。不要把密码写在命令行或脚本中。

```sh
xcrun notarytool store-credentials OmniArrow --apple-id "你的 Apple 账户邮箱" --team-id "你的团队 ID"
```

该操作会向 Apple 验证凭据并将其保存在本机钥匙串。脚本只使用配置名。详见 [Apple 公证流程](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)。

## 4. 按你的目标执行

只想在自己的 Mac 上验证签名时，运行 `python3 release_macos.py sign`。这会使用本机私钥签名，向 Apple 请求安全时间戳，输出以 `-signed.zip` 结尾的文件。不会上传应用进行公证。

准备进行外部分发时，直接运行以下命令。它会对原始预览包的副本签名并**上传签名后的应用到 Apple 公证服务**，不会上传源码或将成品公开发布。无需先运行 `sign`。

```sh
python3 release_macos.py notarize
```

脚本启用 Hardened Runtime 和安全时间戳。Apple 返回 Accepted 后，脚本把公证凭证附加到应用，重新压缩，再从最终 ZIP 解压核验双架构、代码签名、公证凭证和 Gatekeeper 评估。通过后输出 `OmniArrow-版本号-macos-universal-notarized.zip` 和新的 SHA-256。原始 ZIP 保持不变，若成品同名文件已存在，脚本会停止。

若 Apple 拒绝，请保留提交编号，使用 `xcrun notarytool log 提交编号 --keychain-profile OmniArrow` 查看原因。若本机工具或网络中断，可先用 `xcrun notarytool history --keychain-profile OmniArrow` 查询提交状态，避免重复上传。

## 5. 生成拖放安装的 DMG

使用 v3 工具包，保留包内的品牌图、Swift 绘图脚本和布局脚本。进入解压目录，在同一个终端中为本次构建准备环境。

```sh
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install --require-hashes --only-binary=:all: -r requirements-dmg.txt
```

构建时，Swift 使用系统字体绘制普通屏和 Retina 两种分辨率的引导图。`ds-store` 和 `mac-alias` 直接在临时可写映像上记录 Finder 图标位置和背景引用。映像转为只读后，脚本重新挂载并核对布局、文件标识、卷图标及应用内容。构建无需控制 Finder，安装者无需安装这些工具。

接着选择对应的打包方式。

- 运行 `python3 package_dmg.py preview` 可在无开发者证书时检查磁盘映像结构。生成的 `-preview.dmg` 只用于内部检查，Gatekeeper 可能阻止应用启动。请勿发布此文件。
- 第 4 步的公证 ZIP 通过验证后，保留它和原始 ZIP，在同一目录运行 `python3 package_dmg.py notarize`。如已指定证书或配置名，两次调用请保持一致。

后者会验证应用签名身份、应用公证票和 Gatekeeper 结果，将应用与指向 `/Applications` 的链接打包为只读压缩 DMG。脚本使用 Developer ID Application 签署磁盘映像，**向 Apple 单独提交 DMG 进行公证**，附加并校验凭证，再挂载成品检查应用和安装链接，最后输出 `-notarized.dmg` 与 SHA-256。ZIP 和 DMG 是两个可独立下载的成品，分别公证。参考 [Apple 的 Mac 分发包指南](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution)。

如果公证服务超时或连接中断，请保留 `-pending.dmg`。先通过 `xcrun notarytool history --keychain-profile OmniArrow` 查找这次 DMG 的提交编号。Apple 接受后运行 `python3 package_dmg.py notarize --resume-id 提交编号` 验证并完成原有映像，不会再次上传。若遭拒，先查阅日志。请勿发布 pending 文件。

## 6. 发布前验收

双击最终 DMG，核对标题中的版本、从左指向右的蓝色箭头和底部的两步说明。正常图标视图下应只看到左侧的 Omni Arrow 和右侧的「应用程序」快捷方式，图标与名称不应遮住引导文字。用测试账户把应用拖入「应用程序」，等拷贝完成后推出映像，再从「应用程序」打开并核对版本。不要覆盖用户正在使用的安装。

在没有旧版进程干扰的环境下，可运行 `python3 smoke.py "/Applications/Omni Arrow.app/Contents/MacOS/omniarrow"`，使用临时设置验证控制台、三种模式、退出和重启。该检查不会开启共享。

还应在另一台 Mac 或未运行过预览版的用户账户中验收两个成品。确认可从「应用程序」启动、无终端窗口、可从菜单栏退出，并在用户同意后用两台设备验证键鼠配对、跨屏与断线恢复。接收端需要「辅助功能」，主机还需要「输入监控」。Apple 公证不会代替用户授权。
