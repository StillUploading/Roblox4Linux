#!/usr/bin/env bash
# Prepare l'espace de travail r4l a partir des APK Roblox officiels.
# Extrait libroblox.so (split x86_64) et les assets (base.apk) dans R4L_ROOT
# (defaut /tmp/r4l), apres verification de la signature Roblox.
#
# APK recherches dans : R4L_APK_DIR, ./apk, ~/.local/share/roblox4linux/apk
# (un bundle APKMirror .apkm contenant base.apk et split_config.x86_64.apk
#  est aussi accepte et decompresse a la volee).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
R4L_ROOT="${R4L_ROOT:-/tmp/r4l}"
PIN_BASE="fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a"
PIN_SPLIT="51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb"
PIN_CERT="2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a"

if [[ -n "${R4L_APK_DIR:-}" ]]; then
    APK_DIR="$R4L_APK_DIR"
elif compgen -G "$ROOT_DIR/apk/base.apk" >/dev/null || compgen -G "$ROOT_DIR/apk/*.apkm" >/dev/null; then
    APK_DIR="$ROOT_DIR/apk"
else
    APK_DIR="$HOME/.local/share/roblox4linux/apk"
fi

SO="$R4L_ROOT/libroblox.so"
ASSETS="$R4L_ROOT/assets"

if [[ "${R4L_PREPARE_FORCE:-0}" != "1" && -f "$SO" && -d "$ASSETS/assets" ]]; then
    echo "[prepare] deja pret: $SO + $ASSETS/assets"
    exit 0
fi

TMP_APK=""
cleanup() { [[ -n "$TMP_APK" ]] && rm -rf "$TMP_APK"; }
trap cleanup EXIT

if [[ ! -f "$APK_DIR/base.apk" || ! -f "$APK_DIR/split_config.x86_64.apk" ]]; then
    # Bundle APKMirror (.apkm = zip contenant base.apk + splits)
    BUNDLE=""
    for f in "$APK_DIR"/*.apkm; do
        if [[ -f "$f" ]]; then BUNDLE="$f"; break; fi
    done
    if [[ -n "$BUNDLE" ]]; then
        TMP_APK="$(mktemp -d)"
        echo "[prepare] decompression du bundle $BUNDLE"
        unzip -q -o "$BUNDLE" base.apk split_config.x86_64.apk -d "$TMP_APK"
        APK_DIR="$TMP_APK"
    fi
fi

for f in base.apk split_config.x86_64.apk; do
    if [[ ! -f "$APK_DIR/$f" ]]; then
        echo "[prepare] APK manquant: $APK_DIR/$f" >&2
        echo "[prepare] fournir base.apk + split_config.x86_64.apk dans $APK_DIR (ou R4L_APK_DIR)" >&2
        exit 1
    fi
done

if ! command -v apksigner >/dev/null 2>&1; then
    echo "[prepare] apksigner requis pour verifier la signature des APK (paquet apksigner / android-sdk-build-tools)" >&2
    exit 1
fi

for f in base.apk split_config.x86_64.apk; do
    H=$(sha256sum "$APK_DIR/$f" | cut -d' ' -f1)
    CERT=$(apksigner verify --print-certs "$APK_DIR/$f" 2>/dev/null | tr -d '\r' | awk -F': ' '/certificate SHA-256 digest/{print $2; exit}' | tr -d '[:space:]')
    if [[ "$CERT" != "$PIN_CERT" ]]; then
        echo "[prepare] signature refusee pour $f (cert ${CERT:-aucun}, attendu $PIN_CERT)" >&2
        exit 1
    fi
    PIN="$PIN_SPLIT"; [[ "$f" == "base.apk" ]] && PIN="$PIN_BASE"
    if [[ "$H" == "$PIN" ]]; then
        echo "[prepare] $f: sha256 ${H:0:16}... signature Roblox OK"
    else
        echo "[prepare] $f: sha256 ${H:0:16}... (version differente de la version epinglee, signature Roblox OK)" >&2
    fi
done

mkdir -p "$R4L_ROOT"
echo "[prepare] extraction de libroblox.so"
unzip -p "$APK_DIR/split_config.x86_64.apk" lib/x86_64/libroblox.so > "$SO.tmp"
chmod 644 "$SO.tmp"
mv -f "$SO.tmp" "$SO"

echo "[prepare] extraction des assets"
if [[ "${R4L_PREPARE_FORCE:-0}" == "1" ]]; then rm -rf "$ASSETS"; fi
mkdir -p "$ASSETS"
unzip -q -o "$APK_DIR/base.apk" 'assets/*' -d "$ASSETS"

echo "[prepare] pret: $(du -h "$SO" | cut -f1) libroblox.so, $(find "$ASSETS/assets" -type f | wc -l) fichiers assets"
