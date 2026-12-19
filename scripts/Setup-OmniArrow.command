#!/usr/bin/env python3
"""Interactive, maintainer-only setup. Apple handles the password prompt directly."""
import re
import subprocess
import sys

if sys.platform != "darwin" or not sys.stdin.isatty():
    sys.exit("请在 Mac 的终端或 Finder 里运行此配置助手。")

rows = subprocess.check_output(
    ["/usr/bin/security", "find-identity", "-v", "-p", "codesigning"], text=True)
teams = set(re.findall(r'"Developer ID Application: [^"]+ \(([A-Z0-9]{10})\)"', rows))
if len(teams) != 1:
    sys.exit("需要一个有效的 Developer ID Application 团队，请在 Xcode 的 Manage Certificates 中检查。")

tool = ["/usr/bin/xcrun", "notarytool"]
check = subprocess.run(tool + ["history", "--keychain-profile", "OmniArrow"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
if check.returncode == 0:
    print("OmniArrow 公证配置已通过验证，不需要重新设置。")
    sys.exit(0)
if not re.search(r"no keychain password item|not found|could not be found|no credential|does not exist",
                 check.stderr, re.I):
    sys.exit("无法确认原配置是否存在。请检查网络与钥匙串状态，本次未修改配置。")

account = input("请在 Mac 本机输入 Apple 账户邮箱并回车：").strip()
if not re.fullmatch(r"[^@\s]+@[^@\s]+", account) or account.startswith("-"):
    sys.exit("邮箱格式无效，未保存配置。")
print("请在 Apple 工具的密码提示中输入 App 专用密码，输入时不会显示字符。")
result = subprocess.run(tool + ["store-credentials", "OmniArrow", "--apple-id", account,
                                "--team-id", teams.pop()])
if result.returncode:
    sys.exit("Apple 未确认保存成功，请查看上方本机提示。")
print("公证配置已由 Apple 工具存入钥匙串。现在可以回到 Omni Arrow 会话。")
