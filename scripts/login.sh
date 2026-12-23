#!/usr/bin/env bash
# r4l login : ouvre une fenetre de connexion Roblox (WebKitGTK) et exporte
# les cookies de session vers R4L_COOKIE_FILE
# (defaut ~/.local/share/roblox4linux/cookies, persistant entre sessions).
# Aucun binaire/chemin Sober n'est utilise.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/roblox4linux"
OUT="${1:-${R4L_COOKIE_FILE:-$DATA_DIR/cookies}}"
BIN="$ROOT_DIR/target/release/r4l-login"
SRC="$ROOT_DIR/tools/r4l-login.c"

if [[ ! -x "$BIN" || "$SRC" -nt "$BIN" ]]; then
    if ! pkg-config --exists webkit2gtk-4.1; then
        echo "Dependances manquantes : installer libwebkit2gtk-4.1-dev libgtk-3-dev" >&2
        exit 1
    fi
    mkdir -p "$(dirname "$BIN")"
    gcc -O2 -Wall -Wextra "$SRC" -o "$BIN" $(pkg-config --cflags --libs webkit2gtk-4.1)
fi

mkdir -p "$(dirname "$OUT")"
export DISPLAY="${DISPLAY:-:0.0}"
echo "[r4l-login] connectez-vous dans la fenetre ; export vers $OUT"
"$BIN" "$OUT"
rc=$?
if [[ $rc -eq 0 ]]; then
    echo "[r4l-login] cookies enregistres. Lancer : scripts/play.sh <place>"
else
    echo "[r4l-login] connexion annulee (aucun cookie exporte)" >&2
fi
exit $rc
