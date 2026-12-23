#!/usr/bin/env bash
# Desactive le preset de flags et restaure les reglages graphiques d'origine.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SETTINGS="${R4L_ROOT:-/tmp/r4l}/files/appData/GlobalBasicSettings_13.xml"
BACKUP="$ROOT_DIR/options/active_settings_backup.xml"

rm -f "$ROOT_DIR/options/active_flags.json"
if [[ -f "$BACKUP" ]]; then
    mkdir -p "$(dirname "$SETTINGS")"
    cp "$BACKUP" "$SETTINGS"
    rm -f "$BACKUP"
    echo "[options] reglages graphiques d'origine restaures."
fi
echo "[options] preset desactive : retour aux flags par defaut (config/flags_full_phase0.json)."
echo "[options] lance: ./scripts/play.sh"
