#!/usr/bin/env bash
# r4l preflight : vérifie l'hôte, les outils et l'intégrité de l'APK Roblox.
# Sortie 0 si tout est vert, 1 sinon (chaque échec est expliqué).
set -u

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
if [ -n "${APK_DIR:-}" ]; then : ;
elif [ -n "${R4L_APK_DIR:-}" ]; then APK_DIR="$R4L_APK_DIR";
elif compgen -G "$ROOT_DIR/apk/base.apk" >/dev/null || compgen -G "$ROOT_DIR/apk/*.apkm" >/dev/null; then APK_DIR="$ROOT_DIR/apk";
else APK_DIR="$HOME/.local/share/roblox4linux/apk"; fi
R4L="${R4L:-$ROOT_DIR/target/release/r4l}"
PIN_BASE="fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a"
PIN_SPLIT="51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb"
PIN_CERT="2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a"
FAIL=0
ok()   { printf '  [ OK ] %s\n' "$*"; }
warn() { printf '  [WARN] %s\n' "$*"; }
bad()  { printf '  [FAIL] %s\n' "$*"; FAIL=1; }
have() { command -v "$1" >/dev/null 2>&1; }

echo "== r4l preflight =="
echo "-- hôte"
[ "$(uname -m)" = "x86_64" ] && ok "architecture x86_64" || bad "architecture $(uname -m) non supportée (x86_64 requis)"
grep -qw sse4_2 /proc/cpuinfo && ok "SSE4.2 présent" || bad "SSE4.2 absent (libroblox.so l'exige)"
grep -qw avx /proc/cpuinfo && ok "AVX présent" || warn "AVX absent (émulation nécessaire)"
KMAJ=$(uname -r | cut -d. -f1); KMIN=$(uname -r | cut -d. -f2 | cut -d. -f1)
[ "$KMAJ" -gt 5 ] || { [ "$KMAJ" -eq 5 ] && [ "$KMIN" -ge 11 ]; } && ok "noyau $(uname -r) >= 5.11" || bad "noyau trop ancien"
if have vulkaninfo && vulkaninfo --summary 2>/dev/null | grep -q "deviceName"; then
  ok "Vulkan: $(vulkaninfo --summary 2>/dev/null | awk -F'= ' '/deviceName/{print $2; exit}' | tr -s ' ')"
else
  warn "Vulkan indisponible : prévoir le repli OpenGL ES"
fi

echo "-- outils"
for t in cargo gcc apksigner unzip; do have "$t" && ok "$t" || bad "$t manquant"; done
for t in gamemoderun mangohud flatpak; do have "$t" && ok "$t" || warn "$t absent (performance/overlay non mesurables)"; done
[ -x "$R4L" ] && ok "binaire r4l: $R4L" || bad "binaire r4l absent (cargo build --release)"

echo "-- APK ($APK_DIR)"
for f in base.apk split_config.x86_64.apk; do
  if [ -f "$APK_DIR/$f" ]; then
    H=$(sha256sum "$APK_DIR/$f" | cut -d' ' -f1)
    ok "$f présent (sha256 ${H:0:16}…)"
    case "$f" in
      base.apk) [ "$H" = "$PIN_BASE" ] || warn "hash base.apk != version épinglée (mise à jour Roblox ?)" ;;
      split_config.x86_64.apk) [ "$H" = "$PIN_SPLIT" ] || warn "hash split != version épinglée (mise à jour Roblox ?)" ;;
    esac
  else
    bad "$f absent (fournir les APK Roblox officiels dans $APK_DIR ou R4L_APK_DIR)"
  fi
done

if [ -f "$APK_DIR/split_config.x86_64.apk" ] && have apksigner; then
  for f in base.apk split_config.x86_64.apk; do
    [ -f "$APK_DIR/$f" ] || continue
    CERT=$(apksigner verify --print-certs "$APK_DIR/$f" 2>/dev/null | tr -d '\r' | awk -F': ' '/certificate SHA-256 digest/{print $2; exit}' | tr -d '[:space:]')
    if [ "$CERT" = "$PIN_CERT" ]; then
      ok "signature $f: CN=Roblox Corporation (cert SHA-256 ${CERT:0:16}…)"
    else
      bad "signature $f inattendue (obtenu: ${CERT:-aucune}) — NE PAS EXÉCUTER"
    fi
  done
fi

if [ -x "$R4L" ]; then
  echo "-- selftest chargeur"
  "$R4L" selftest >/dev/null 2>&1 && ok "r4l selftest" || bad "r4l selftest"
fi

echo "== résultat: $([ $FAIL -eq 0 ] && echo OK || echo ECHEC) =="
exit $FAIL
