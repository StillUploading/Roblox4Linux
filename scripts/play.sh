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
# If /tmp/r4l (or its cache) was created by another user (e.g. root), fall
# back to a per-user work directory instead of failing with permission errors.
if [[ -e "$R4L_ROOT" && ! -w "$R4L_ROOT" ]] || [[ -e "$R4L_ROOT/cache" && ! -w "$R4L_ROOT/cache" ]]; then
    ALT_ROOT="/tmp/r4l-$(id -u)"
    if [[ -e "$ALT_ROOT" && ! -w "$ALT_ROOT" ]]; then ALT_ROOT="/tmp/r4l-$(id -u)-$$"; fi
    echo "[play] WARNING: $R4L_ROOT is not writable (left over by another user); using $ALT_ROOT" >&2
    R4L_ROOT="$ALT_ROOT"
fi
export R4L_ROOT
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
        echo "unknown option: $1 (usage: play.sh [seconds] | play.sh <place_id> [seconds])" >&2
        exit 2
        ;;
    *)
        if [[ ! "$1" =~ ^[0-9]+$ ]]; then
            echo "invalid place_id: $1 (number expected, or nothing for the menu)" >&2
            exit 2
        fi
        MODE="game"
        PLACE="$1"
        HOLD="${R4L_HOLD:-${2:-}}"
        ;;
esac

DEFAULT_BIN="$ROOT_DIR/target/release/r4l"
if [[ ! -x "$R4L_BIN" ]]; then
    if [[ "$R4L_BIN" == "$DEFAULT_BIN" ]]; then
        if ! command -v cargo >/dev/null 2>&1; then
            echo "[play] r4l is not built and cargo was not found; install Rust/Cargo first" >&2
            exit 1
        fi
        echo "[play] r4l is not built; running cargo build --release..."
        if ! (cd "$ROOT_DIR" && cargo build --release); then
            echo "[play] ERROR: cargo build --release failed" >&2
            exit 1
        fi
    fi
    if [[ ! -x "$R4L_BIN" ]]; then
        echo "[play] r4l not found: $R4L_BIN (run: cargo build --release)" >&2
        exit 1
    fi
fi

# Check the installed APKs and only download when an update is really needed.
if [[ -z "${R4L_APK_DIR:-}" ]]; then
    if [[ -f "$ROOT_DIR/apk/base.apk" || -f "$ROOT_DIR/apk/split_config.x86_64.apk" ]]; then
        APK_DIR="$ROOT_DIR/apk"
    else
        APK_DIR="$HOME/.local/share/roblox4linux/apk"
    fi
else
    APK_DIR="$R4L_APK_DIR"
fi
if [[ -x "$ROOT_DIR/scripts/install.sh" ]]; then
    if [[ -f "$APK_DIR/base.apk" && -f "$APK_DIR/split_config.x86_64.apk" ]]; then
        if "$ROOT_DIR/scripts/install.sh" --check-only --dir "$APK_DIR"; then
            APK_CHECK_RC=0
        else
            APK_CHECK_RC=$?
        fi
        if [[ "$APK_CHECK_RC" == "10" ]]; then
            echo "[play] APK update available; running scripts/install.sh..."
            if ! "$ROOT_DIR/scripts/install.sh" --dir "$APK_DIR"; then
                echo "[play] WARNING: APK update failed; continuing with current files" >&2
            fi
        elif [[ "$APK_CHECK_RC" != "0" ]]; then
            echo "[play] WARNING: cannot check latest APK (offline?); continuing with current files" >&2
        fi
    else
        echo "[play] APK files missing; running scripts/install.sh..."
        if ! "$ROOT_DIR/scripts/install.sh" --dir "$APK_DIR"; then
            echo "[play] WARNING: APK installation failed" >&2
        fi
    fi
fi

if [[ ! -f "$SO" || ! -d "$ASSETS/assets" ]]; then
    R4L_ROOT="$R4L_ROOT" "$ROOT_DIR/scripts/prepare.sh"
fi
if [[ ! -f "$SO" ]]; then
    echo "libroblox.so not found: $SO" >&2
    exit 1
fi
if [[ ! -d "$ASSETS/assets" ]]; then
    echo "Roblox assets not found: $ASSETS/assets" >&2
    exit 1
fi

# Un seul client a la fois : evite les fenetres et caches concurrents.
ps -eo pid,comm | awk '$2=="r4l"{print $1}' | xargs -r kill -9 2>/dev/null || true

mkdir -p "$R4L_ROOT"

# Les reglages du moteur (GlobalBasicSettings_13.xml, stockage persistant...)
# vivent dans files/. On les place dans ~/.local/share/roblox4linux/files pour
# qu'ils survivent au nettoyage de /tmp et aux redemarrages, puis on expose ce
# dossier via un lien dans /tmp/r4l/files.
PERSIST_FILES="${XDG_DATA_HOME:-$HOME/.local/share}/roblox4linux/files"
mkdir -p "$(dirname "$PERSIST_FILES")"

if [[ "${R4L_RESET:-0}" == "1" ]]; then
    rm -rf "$R4L_ROOT/cache" "$R4L_ROOT/external"
    if [[ -L "$R4L_ROOT/files" ]]; then rm -f "$R4L_ROOT/files"; fi
    rm -rf "$R4L_ROOT/files"
    rm -rf "$PERSIST_FILES"
fi

# Cache : toujours repartir propre pour eviter les etats corrompus/SIGFPE.
rm -rf "$R4L_ROOT/cache" "$R4L_ROOT/external"

# Migration : un ancien /tmp/r4l/files (vrai dossier) est fusionne dans le
# dossier persistant (ses fichiers les plus recents ecrasent les anciens).
if [[ -d "$R4L_ROOT/files" && ! -L "$R4L_ROOT/files" ]]; then
    mkdir -p "$PERSIST_FILES"
    cp -a "$R4L_ROOT/files/." "$PERSIST_FILES/" 2>/dev/null || true
    rm -rf "$R4L_ROOT/files"
fi
if [[ ! -d "$PERSIST_FILES" ]]; then
    mkdir -p "$PERSIST_FILES"
    if [[ -d "$HYDRATED" ]]; then
        cp -a "$HYDRATED/." "$PERSIST_FILES/" 2>/dev/null || true
    fi
fi
if [[ -L "$R4L_ROOT/files" ]]; then rm -f "$R4L_ROOT/files"; fi
ln -sfn "$PERSIST_FILES" "$R4L_ROOT/files"
rm -rf "$R4L_ROOT/files/appData/logs"

export DISPLAY="${DISPLAY:-:0.0}"
if [[ -n "$HOLD" ]]; then
    export R4L_HOLD="$HOLD"
    DURATION="${HOLD}s"
else
    unset R4L_HOLD || true
    DURATION="until window is closed"
fi
export R4L_LOG_BASE="${R4L_LOG_BASE:-1}"
export R4L_JNI_NOFORK="${R4L_JNI_NOFORK:-1}"

# Preset de flags optionnel (options/ultra.sh -> options/active_flags.json).
if [[ -z "${R4L_CLIENT_SETTINGS_FILE:-}" && -f "$ROOT_DIR/options/active_flags.json" ]]; then
    export R4L_CLIENT_SETTINGS_FILE="$ROOT_DIR/options/active_flags.json"
    echo "[play] active flags preset: options/active_flags.json"
fi

if [[ "$MODE" == "game" ]]; then
    export R4L_START_GAME=1
    export R4L_PLACE_ID="$PLACE"
    echo "[play] experience place $PLACE ($DURATION) (DISPLAY=$DISPLAY)"
else
    echo "[play] Home menu ($DURATION) (DISPLAY=$DISPLAY)"
fi

cd "$ROOT_DIR"
exec "$R4L_BIN" run "$SO"
