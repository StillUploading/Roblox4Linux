#!/usr/bin/env bash
# Lanceur fiable pour r4l (Roblox4Linux).
# Usage :
#   scripts/play.sh                                # ouvre le menu, jusqu'a fermeture
#   scripts/play.sh --home|--menu                  # idem, explicite
#   scripts/play.sh <place_id>                     # lance une experience, jusqu'a fermeture
#   scripts/play.sh [--menu] <secondes> | <place_id> <secondes>  # limite la duree
#
# Variables utiles :
#   R4L_ROOT=/tmp/r4l          dossier de travail (libroblox.so, assets, cache...)
#   R4L_APK_DIR=...            dossier des APK officiels (defaut ./apk)
#   R4L_BIN=target/release/r4l binaire r4l a utiliser
#   R4L_RESET=1                force un etat propre (cache + files) au demarrage
#   R4L_LOG_BASE=1             logs detailles (par defaut dans ce lanceur)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
R4L_ROOT="${R4L_ROOT:-/tmp/r4l}"
R4L_BIN="${R4L_BIN:-$ROOT_DIR/target/release/r4l}"
SO="$R4L_ROOT/libroblox.so"
ASSETS="$R4L_ROOT/assets"
HYDRATED="$R4L_ROOT/files.hydrated"

MODE="home"
PLACE="1818"
HOLD="${R4L_HOLD:-}"
case "${1:-}" in
    --home|--menu|--home-menu|-m|home|menu)
        MODE="home"
        shift
        HOLD="${R4L_HOLD:-${1:-}}"
        ;;
    "")
        MODE="home"
        ;;
    -*)
        echo "option inconnue: $1 (usage: play.sh [secondes] | play.sh <place_id> [secondes])" >&2
        exit 2
        ;;
    *)
        if [[ ! "$1" =~ ^[0-9]+$ ]]; then
            echo "place_id invalide: $1 (nombre attendu, ou rien pour le menu)" >&2
            exit 2
        fi
        MODE="game"
        PLACE="$1"
        HOLD="${R4L_HOLD:-${2:-}}"
        ;;
esac

if [[ ! -x "$R4L_BIN" ]]; then
    echo "r4l introuvable: $R4L_BIN (lancer: cargo build --release)" >&2
    exit 1
fi
if [[ ! -f "$SO" || ! -d "$ASSETS/assets" ]]; then
    R4L_ROOT="$R4L_ROOT" "$ROOT_DIR/scripts/prepare.sh"
fi
if [[ ! -f "$SO" ]]; then
    echo "libroblox.so introuvable: $SO" >&2
    exit 1
fi
if [[ ! -d "$ASSETS/assets" ]]; then
    echo "assets Roblox introuvables: $ASSETS/assets" >&2
    exit 1
fi

# Un seul client a la fois : evite les fenetres et caches concurrents.
ps -eo pid,comm | awk '$2=="r4l"{print $1}' | xargs -r kill -9 2>/dev/null || true

mkdir -p "$R4L_ROOT"
if [[ "${R4L_RESET:-0}" == "1" ]]; then
    rm -rf "$R4L_ROOT/cache" "$R4L_ROOT/files" "$R4L_ROOT/external"
fi

# Cache : toujours repartir propre pour eviter les etats corrompus/SIGFPE.
rm -rf "$R4L_ROOT/cache" "$R4L_ROOT/external"
if [[ ! -d "$R4L_ROOT/files" ]]; then
    if [[ -d "$HYDRATED" ]]; then
        cp -a "$HYDRATED" "$R4L_ROOT/files"
    else
        mkdir -p "$R4L_ROOT/files"
    fi
fi
rm -rf "$R4L_ROOT/files/appData/logs"

export DISPLAY="${DISPLAY:-:0.0}"
if [[ -n "$HOLD" ]]; then
    export R4L_HOLD="$HOLD"
    DUREE="pendant ${HOLD}s"
else
    unset R4L_HOLD || true
    DUREE="jusqu'a fermeture de la fenetre"
fi
export R4L_LOG_BASE="${R4L_LOG_BASE:-1}"
export R4L_JNI_NOFORK="${R4L_JNI_NOFORK:-1}"

# Preset de flags optionnel (options/ultra.sh -> options/active_flags.json).
if [[ -z "${R4L_CLIENT_SETTINGS_FILE:-}" && -f "$ROOT_DIR/options/active_flags.json" ]]; then
    export R4L_CLIENT_SETTINGS_FILE="$ROOT_DIR/options/active_flags.json"
    echo "[play] preset de flags actif: options/active_flags.json"
fi

if [[ "$MODE" == "game" ]]; then
    export R4L_START_GAME=1
    export R4L_PLACE_ID="$PLACE"
    echo "[play] experience place $PLACE ($DUREE) (DISPLAY=$DISPLAY)"
else
    echo "[play] menu Home ($DUREE) (DISPLAY=$DISPLAY)"
fi

cd "$ROOT_DIR"
exec "$R4L_BIN" run "$SO"
