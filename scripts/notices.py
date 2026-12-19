"""Collect dependency license notices from exactly the versions installed locally."""
import json
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
target = sys.argv[1] if len(sys.argv) > 1 else None
args = ["cargo", "metadata", "--locked", "--format-version", "1"]
if target:
    args += ["--filter-platform", target]
meta = json.loads(subprocess.check_output(args, cwd=root))
blocks = {}
packages = []
for p in meta["packages"]:
    if p["source"]:
        packages.append((p["name"] + " " + p["version"], p["license"], Path(p["manifest_path"]).parent))
for name in ["react", "react-dom", "scheduler", "lucide-react"]:
    path = root / "web" / "node_modules" / name
    p = json.loads((path / "package.json").read_text(encoding="utf-8"))
    packages.append((name + " " + p["version"], p["license"], path))
packages.append(("Omni Arrow UI fallbacks (Noto Sans SC & JP subsets)", "OFL-1.1",
                 root / "locales/fonts"))
for package, license_id, folder in sorted(packages):
    print(package, "·", license_id)
    for file in sorted(folder.iterdir()):
        if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING", "COPYRIGHT", "OFL.TXT")):
            content = file.read_text(encoding="utf-8", errors="replace").strip()
            blocks.setdefault(content, []).append(package)
for content, names in blocks.items():
    print("\n" + "-" * 72 + "\n" + ", ".join(names) + "\n\n" + content)
