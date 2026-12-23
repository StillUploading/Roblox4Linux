#!/usr/bin/env bash
# Active le preset "ultra qualite" : flags de rendu pousses + qualite graphique
# Roblox forcee au maximum (GlobalBasicSettings_13.xml).
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE="$ROOT_DIR/config/flags_full_phase0.json"
OUT="$ROOT_DIR/options/active_flags.json"
SETTINGS="${R4L_ROOT:-/tmp/r4l}/files/appData/GlobalBasicSettings_13.xml"
BACKUP="$ROOT_DIR/options/active_settings_backup.xml"

if [[ ! -f "$BASE" ]]; then echo "[options] base file not found: $BASE" >&2; exit 1; fi

python3 - "$BASE" "$OUT" <<'PY'
import json, sys
base, out = sys.argv[1], sys.argv[2]
d = json.load(open(base)); a = d["applicationSettings"]
preset = {
    # Streaming / textures
    "DFIntSlimAssetFetchStreamingRadiusPercentage": "100",
    "DFIntSlimTransitionStreamingRadiusPercentage": "100",
    "DFIntPerformanceControlTextureQualityBestUtility": "300000",
    "FIntPerformanceControlStaticTextureQualityBestUtility": "300000",
    "DFIntPerformanceControlTextureStreamingAntiFlappingThreshold": "100",
    # Eclairage / ombres
    "FFlagRenderUnifiedLighting16": "True",
    "FFlagRenderUnifiedLightingForwardCompatibleRbxl2": "True",
    "FFlagRenderLegacyShadowsQualityRefactor": "True",
    "FFlagSlimCastShadows": "True",
    "FFlagSlimCastShadowsTransparent": "True",
    "FFlagRenderFixBrokenAvatarShadow": "True",
    "FFlagPerformanceControlHarmonyShadowModeEnabled2": "False",
    # Empeche la qualite auto de baisser / desactive le service de bridage
    "FFlagPerformanceControlComputePrimaryTunablesEnabled3": "False",
    "FFlagPerformanceControlManageComputeEnabled10": "False",
    "FFlagEnablePerformanceControlService1": "False",
}
a.update(preset)
with open(out, "w") as f:
    json.dump({"applicationSettings": a}, f, separators=(",", ":")); f.write("\n")
print(f"[options] ultra preset written: {out} ({len(preset)} flags changed, {len(a)} total)")
PY

if [[ -f "$SETTINGS" ]]; then
    if [[ ! -f "$BACKUP" ]]; then cp "$SETTINGS" "$BACKUP"; fi
    python3 - "$SETTINGS" <<'PY'
import re, sys
p = sys.argv[1]; s = open(p).read()
def set_int(name, val):
    global s
    s, n = re.subn(rf'(<int name="{name}">)[^<]*(</int>)', rf'\g<1>{val}\g<2>', s)
    return n
def set_bool(name, val):
    global s
    s, n = re.subn(rf'(<bool name="{name}">)[^<]*(</bool>)', rf'\g<1>{val}\g<2>', s)
    return n
def set_token(name, val):
    global s
    s, n = re.subn(rf'(<token name="{name}">)[^<]*(</token>)', rf'\g<1>{val}\g<2>', s)
    return n
changed = 0
changed += set_int("GraphicsQualityLevel", 10)
changed += set_int("QualityResetLevel", 10)
changed += set_bool("MaxQualityEnabled", "true")
changed += set_token("SavedQualityLevel", 10)
open(p, "w").write(s)
print(f"[options] Roblox graphics quality forced to maximum ({changed} settings changed)")
PY
else
    echo "[options] $SETTINGS not found: run the game once, then run ./options/ultra.sh again to force maximum quality."
fi

echo "[options] ultra preset active. Run: ./scripts/play.sh"
echo "[options] return to default flags/settings: ./options/default.sh"
