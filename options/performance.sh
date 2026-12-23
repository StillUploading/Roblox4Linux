#!/usr/bin/env bash
# Active le preset "performance" : qualite graphique basse, ombres/textures reduites.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE="$ROOT_DIR/config/flags_full_phase0.json"
OUT="$ROOT_DIR/options/active_flags.json"
SETTINGS="${R4L_ROOT:-/tmp/r4l}/files/appData/GlobalBasicSettings_13.xml"
BACKUP="$ROOT_DIR/options/active_settings_backup.xml"

if [[ ! -f "$BASE" ]]; then echo "[options] base introuvable: $BASE" >&2; exit 1; fi

python3 - "$BASE" "$OUT" <<'PY'
import json, sys
base, out = sys.argv[1], sys.argv[2]
d = json.load(open(base)); a = d["applicationSettings"]
preset = {
    # Streaming / textures reduits
    "DFIntSlimAssetFetchStreamingRadiusPercentage": "25",
    "DFIntSlimTransitionStreamingRadiusPercentage": "25",
    "DFIntPerformanceControlTextureQualityBestUtility": "80000",
    "FIntPerformanceControlStaticTextureQualityBestUtility": "80000",
    # Ombres / eclairage allege
    "FFlagRenderUnifiedLighting16": "False",
    "FFlagRenderUnifiedLightingForwardCompatibleRbxl2": "False",
    "FFlagRenderLegacyShadowsQualityRefactor": "False",
    "FFlagSlimCastShadows": "False",
    "FFlagSlimCastShadowsTransparent": "False",
    "FFlagRenderFixBrokenAvatarShadow": "False",
    "FFlagPerformanceControlHarmonyShadowModeEnabled2": "True",
    # Laisse la qualite auto / le service de perf actifs
    "FFlagPerformanceControlComputePrimaryTunablesEnabled3": "True",
    "FFlagPerformanceControlManageComputeEnabled10": "True",
    "FFlagEnablePerformanceControlService1": "True",
}
a.update(preset)
with open(out, "w") as f:
    json.dump({"applicationSettings": a}, f, separators=(",", ":")); f.write("\n")
print(f"[options] preset performance ecrit: {out} ({len(preset)} flags modifies, {len(a)} au total)")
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
changed += set_int("GraphicsQualityLevel", 1)
changed += set_int("QualityResetLevel", 1)
changed += set_bool("MaxQualityEnabled", "false")
changed += set_token("SavedQualityLevel", 1)
open(p, "w").write(s)
print(f"[options] qualite graphique Roblox forcee au minimum ({changed} reglages modifies)")
PY
else
    echo "[options] $SETTINGS absent : lance une fois le jeu puis relance ./options/performance.sh pour forcer la qualite basse."
fi

echo "[options] preset performance actif. Lance: ./scripts/play.sh"
echo "[options] retour aux flags/reglages par defaut: ./options/default.sh"
