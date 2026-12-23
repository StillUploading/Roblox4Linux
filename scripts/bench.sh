#!/usr/bin/env bash
# r4l bench : lance r4l (Roblox4Linux) sous MangoHud pour mesurer les performances.
# Usage : scripts/bench.sh [place_id] [nom=baseline] [secondes=60]
set -euo pipefail

PLACE="${1:-1818}"
NAME="${2:-baseline}"
SECS="${3:-60}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="${OUT_DIR:-$HOME/r4l-bench}"
mkdir -p "$OUT"
CSV="$OUT/$NAME.csv"
rm -f "$CSV"

MH="fps,frametime,cpu_load,gpu_load,ram,vram,output_file=$CSV"
echo "[r4l-bench] place=$PLACE nom='$NAME' csv=$CSV"
if command -v gamemoderun >/dev/null 2>&1; then
  GAMEMODERUN="gamemoderun"
else
  GAMEMODERUN=""
fi
MANGOHUD=1 MANGOHUD_CONFIG="$MH" $GAMEMODERUN "$ROOT_DIR/scripts/play.sh" "$PLACE" "$SECS"
echo "[r4l-bench] terminé. Analyse : python3 scripts/bench_parse.py $CSV"
