#!/usr/bin/env bash
# Preset "ultra optimise" : aucune texture/ombre inutile, qualite minimale,
# service de performance actif. La distance de rendu (streaming) est reglable.
#
# Usage :
#   ./options/ultra_optimized.sh [distance]   # distance = 10..100 (defaut 40)
#   R4L_RENDER_DISTANCE=25 ./options/ultra_optimized.sh
#   ./scripts/play.sh
#   ./options/default.sh
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE="$ROOT_DIR/config/flags_full_phase0.json"
OUT="$ROOT_DIR/options/active_flags.json"
SETTINGS="${R4L_ROOT:-/tmp/r4l}/files/appData/GlobalBasicSettings_13.xml"
BACKUP="$ROOT_DIR/options/active_settings_backup.xml"

DISTANCE="${1:-${R4L_RENDER_DISTANCE:-40}}"
if ! [[ "$DISTANCE" =~ ^[0-9]+$ ]]; then
    echo "[options] distance invalide: $DISTANCE (entier 10..100 attendu)" >&2
    exit 2
fi
if (( DISTANCE < 10 )); then DISTANCE=10; fi
if (( DISTANCE > 100 )); then DISTANCE=100; fi
if [[ ! -f "$BASE" ]]; then echo "[options] base introuvable: $BASE" >&2; exit 1; fi

python3 - "$BASE" "$OUT" "$DISTANCE" <<'PY'
import json, sys
base, out, distance = sys.argv[1], sys.argv[2], int(sys.argv[3])
d = json.load(open(base)); a = d["applicationSettings"]

preset = {
    # Distance de rendu / streaming reglable (pourcentage 10..100)
    "DFIntSlimAssetFetchStreamingRadiusPercentage": str(distance),
    "DFIntSlimTransitionStreamingRadiusPercentage": str(distance),
    "FFlagUseDrawDistanceForFrustumStreamingFarPlane": "True",

    # Textures : qualite minimale, streaming reduit
    "DFIntPerformanceControlTextureQualityBestUtility": "1000",
    "FIntPerformanceControlStaticTextureQualityBestUtility": "1000",
    "FFlagTM2RuntimeTextureDisableStreaming": "True",
    "FFlagTextureManager2SupportLegacyStreaming": "True",
    "FFlagTextureManager2SupportLegacyStreaming2": "False",
    # Fallback couleur unie / textures ignorees (flags debug du moteur)
    "FFlagDebugTextureUseRedFallback": "True",
    "FFlagTextureManager2DisableBudgetControl": "True",
    "FFlagDebugDisableTexturePackAssetManagerPreview": "True",
    "DFIntDebugTextureManagerSkipMips": "32",
    "DFIntRenderTextureMipBias": "10",
    "DFIntTextureCompositorLowResFactor": "64",

    # Ombres / eclairage : desactives au maximum
    "FFlagSlimCastShadows": "False",
    "FFlagSlimCastShadowsTransparent": "False",
    "FFlagRenderLegacyShadowsQualityRefactor": "False",
    "FFlagRenderFixBrokenAvatarShadow": "False",
    "FFlagRenderUnifiedLighting16": "False",
    "FFlagRenderUnifiedLightingForwardCompatibleRbxl2": "False",
    "FFlagRenderUnifiedLightingNew": "False",
    "DFFlagFRMParticleDrawDistanceFade": "False",
    "FFlagAXBackgroundDisableFogWhileActive": "False",

    # PerformanceControl / qualite auto actifs pour brider au maximum
    "FFlagPerformanceControlComputePrimaryTunablesEnabled3": "True",
    "FFlagPerformanceControlManageComputeEnabled10": "True",
    "FFlagEnablePerformanceControlService1": "True",
    "FFlagPerformanceControlHarmonyShadowModeEnabled2": "True",
    "FFlagPerformanceControlEnableMultiResourceOrchestrator2": "True",
    "FFlagPerformanceControlBudgetSystemRollout10": "True",
}
a.update(preset)
with open(out, "w") as f:
    json.dump({"applicationSettings": a}, f, separators=(",", ":")); f.write("\n")
print(f"[options] preset ultra_optimized ecrit: {out} ({len(preset)} flags, distance={distance}%)")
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
print(f"[options] qualite graphique forcee au minimum ({changed} reglages modifies)")
PY
else
    echo "[options] $SETTINGS absent : lance une fois le jeu puis relance ./options/ultra_optimized.sh $DISTANCE."
fi

echo "[options] preset ultra_optimized actif (distance de rendu ${DISTANCE}%)."
echo "[options] regler la distance: ./options/ultra_optimized.sh 25   (10..100)"
echo "[options] retour aux reglages par defaut: ./options/default.sh"
