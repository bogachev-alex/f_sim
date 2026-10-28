#!/usr/bin/env bash
# One-time setup of the DSH profile `fsim` (lean tools + fsim-dsh bundle). Idempotent.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
home="${DSH_HOME:-$HOME/.dsh}"
prof="$home/profiles/fsim"
command -v dsh >/dev/null || { echo "dsh not found: npm i -g @deepseek-ai/dsh@next" >&2; exit 1; }
mkdir -p "$prof"
cp "$root/tools/dsh/profile/cordis.patch.yml" "$prof/cordis.patch.yml"
[ -f "$prof/cordis.yml" ] || printf '[]\n' > "$prof/cordis.yml"
[ -f "$prof/pnpm-workspace.yaml" ] || printf 'packages:\n  - .\n\nnodeLinker: hoisted\nautoInstallPeers: false\n' > "$prof/pnpm-workspace.yaml"
cp "$root/tools/dsh/profile/package.json" "$prof/package.json"
# pnpm is not required: link the bundle into the profile by hand (same result as `dsh plugin add link:`).
mkdir -p "$prof/node_modules"
ln -sfn "$root/tools/dsh/plugin" "$prof/node_modules/fsim-dsh"
python3 - "$prof/package.json" "$root/tools/dsh/plugin" <<'PY'
import json, sys
p, plugin = sys.argv[1], sys.argv[2]
d = json.load(open(p))
d.setdefault("dependencies", {})["fsim-dsh"] = "link:" + plugin
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
for name in ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-headless", "fsim-dsh"]:
    if name not in b:
        b.append(name)
json.dump(d, open(p, "w"), indent=2)
PY
echo "profile fsim ready at $prof"
