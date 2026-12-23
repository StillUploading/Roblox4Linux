#!/usr/bin/env bash
# Without an account: fetch the latest Roblox x86_64 APKs from a public mirror,
# verify the Roblox signature/hash and install them for r4l.
#
# Usage:
#   scripts/install.sh [--source auto|rbxoffsets|apkpure] [--dir <apk_dir>] [--no-prepare] [--check-only]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SOURCE="auto"
TARGET_DIR=""
DO_PREPARE=1
CHECK_ONLY=0
PIN_CERT="2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a"
MIN_SUPPORTED_VERSION="${R4L_MIN_APK_VERSION:-2.745.1142}"
PACKAGE="com.roblox.client"
UA="Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120 Safari/537.36"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --source) SOURCE="${2:-}"; shift 2 ;;
        --dir) TARGET_DIR="${2:-}"; shift 2 ;;
        --no-prepare) DO_PREPARE=0; shift ;;
        --check-only) CHECK_ONLY=1; shift ;;
        -h|--help)
            echo "Usage: scripts/install.sh [--source auto|rbxoffsets|apkpure] [--dir <apk_dir>] [--no-prepare] [--check-only]"
            exit 0 ;;
        *) echo "[install] unknown argument: $1" >&2; exit 2 ;;
    esac
done

case "$SOURCE" in auto|apkpure|rbxoffsets) ;; *) echo "[install] invalid source: $SOURCE" >&2; exit 2 ;; esac
if [[ -z "$TARGET_DIR" ]]; then
    if [[ -n "${R4L_APK_DIR:-}" ]]; then TARGET_DIR="$R4L_APK_DIR"
    elif [[ -d "$ROOT_DIR/apk" ]]; then TARGET_DIR="$ROOT_DIR/apk"
    else TARGET_DIR="$HOME/.local/share/roblox4linux/apk"; fi
fi

for tool in curl unzip sha256sum apksigner python3; do
    command -v "$tool" >/dev/null 2>&1 || { echo "[install] missing tool: $tool" >&2; exit 1; }
done

TMP="$(mktemp -d)"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

log() { echo "[install] $*"; }
die() { echo "[install] ERROR: $*" >&2; exit 1; }

verify_apk() {
    local f="$1" expected_version="${2:-}"
    local out
    out="$(apksigner verify --print-certs "$f" 2>&1)" || die "APK signature verification failed: $f"
    grep -q "$PIN_CERT" <<<"$out" || die "APK is not signed by Roblox Corporation: $f"
    unzip -Z1 "$f" > "$TMP/list.txt" 2>/dev/null || die "cannot list APK: $f"
    grep -q '^lib/x86_64/libroblox.so$' "$TMP/list.txt" || die "APK has no x86_64 libroblox.so: $f"
    local manifest
    manifest="$(unzip -p "$f" AndroidManifest.xml 2>/dev/null | strings -el || true)"
    grep -qx "$PACKAGE" <<<"$manifest" || die "unexpected package in $f (expected $PACKAGE)"
    if [[ -n "$expected_version" ]]; then
        grep -Fxq "$expected_version" <<<"$manifest" || die "unexpected version in $f (expected $expected_version)"
    fi
    log "signature OK (Roblox), package $PACKAGE, x86_64 OK: $(basename "$f")"
    log "  sha256: $(sha256sum "$f" | cut -d' ' -f1)"
}

installed_version() {
    local f="$TARGET_DIR/base.apk"
    [[ -f "$f" ]] || { echo ""; return; }
    unzip -p "$f" AndroidManifest.xml 2>/dev/null | strings -el 2>/dev/null \
        | grep -E '^2\.[0-9]+\.[0-9]+$' | head -1 || true
}

version_ge() {
    python3 - "$1" "$2" <<'PYV'
import sys
def v(s):
    try: return tuple(int(x) for x in s.split("."))
    except Exception: return (0,)
a, b = v(sys.argv[1]), v(sys.argv[2])
sys.exit(0 if a >= b else 1)
PYV
}

rbx_meta() {
    curl -fsSL --max-time 20 -A "$UA" 'https://rbxoffsets.com/download/android/latest?json=1' -o "$TMP/offset.json" || return 1
    python3 - "$TMP/offset.json" <<'PYJ'
import json,sys
d=json.load(open(sys.argv[1]))
print(d.get("version",""), d.get("versionCode",""), d.get("sha256",""), d.get("kind",""), d.get("url",""), d.get("sizeBytes",""))
PYJ
}

# Returns 0 and extracts base.apk + split_config.x86_64.apk into $TMP/out
try_apkpure() {
    log "querying APKPure (no account)..."
    local loc
    loc="$(curl -fsSI --max-time 20 -A "$UA" 'https://d.apkpure.com/b/XAPK/com.roblox.client?version=latest' 2>/dev/null \
        | tr -d '\r' | awk -F': ' 'tolower($1)=="location"{print $2}')" || true
    [[ -n "$loc" ]] || { log "APKPure: no download location"; return 1; }
    log "downloading XAPK from APKPure..."
    curl -fsSL --max-time 300 -A "$UA" -e 'https://apkpure.com/' -o "$TMP/roblox.xapk" "$loc" || { log "APKPure: download failed"; return 1; }

    local info
    info="$(unzip -p "$TMP/roblox.xapk" manifest.json 2>/dev/null | python3 -c '
import json,sys
try: d=json.load(sys.stdin)
except Exception: sys.exit(1)
base=""; split=""
for s in d.get("split_apks",[]):
    f=s.get("file",""); aid=s.get("id","")
    if aid=="base": base=f
    if "x86_64" in aid or "x86_64" in f: split=f
print(d.get("version_name",""), d.get("version_code",""), base, split)
')" || { log "APKPure: invalid XAPK manifest"; return 1; }
    local ver vcode base split
    read -r ver vcode base split <<<"$info"
    log "APKPure version: ${ver:-?} (versionCode ${vcode:-?})"
    if [[ -z "$split" || -z "$base" ]]; then
        log "APKPure XAPK has no x86_64 split (base='$base', x86_64='$split')"
        return 1
    fi
    mkdir -p "$TMP/out"
    unzip -p "$TMP/roblox.xapk" "$base" > "$TMP/out/base.apk" || return 1
    unzip -p "$TMP/roblox.xapk" "$split" > "$TMP/out/split_config.x86_64.apk" || return 1
    verify_apk "$TMP/out/base.apk" ""
    verify_apk "$TMP/out/split_config.x86_64.apk" ""
    return 0
}

try_rbxoffsets() {
    log "querying rbxoffsets API (no account)..."
    curl -fsSL --max-time 30 -A "$UA" 'https://rbxoffsets.com/download/android/latest?json=1' -o "$TMP/offset.json" || { log "rbxoffsets: API failed"; return 1; }
    local info
    info="$(python3 - "$TMP/offset.json" <<'PY'
import json,sys
d=json.load(open(sys.argv[1]))
print(d.get("version",""), d.get("versionCode",""), d.get("sha256",""), d.get("kind",""), d.get("url",""), d.get("sizeBytes",""))
PY
)" || { log "rbxoffsets: invalid JSON"; return 1; }
    local ver vcode sha kind url size
    read -r ver vcode sha kind url size <<<"$info"
    [[ -n "$url" && -n "$sha" ]] || { log "rbxoffsets: incomplete metadata"; return 1; }
    [[ "$kind" == "apk" ]] || { log "rbxoffsets: unsupported kind '$kind' (expected apk)"; return 1; }
    log "rbxoffsets version: $ver (versionCode $vcode, kind $kind, ${size:-?} bytes)"
    mkdir -p "$TMP/out"
    log "downloading universal APK..."
    curl -fsSL --max-time 600 -A "$UA" -o "$TMP/out/base.apk" "$url" || { log "rbxoffsets: download failed"; return 1; }
    local got
    got="$(sha256sum "$TMP/out/base.apk" | cut -d' ' -f1)"
    [[ "${got,,}" == "${sha,,}" ]] || die "SHA-256 mismatch: got $got, expected $sha"
    log "SHA-256 matches source metadata: $got"
    verify_apk "$TMP/out/base.apk" "$ver"
    # The universal APK contains x86_64 libs + assets and is accepted by
    # prepare.sh as both base and split (same signed Roblox APK).
    ln -f "$TMP/out/base.apk" "$TMP/out/split_config.x86_64.apk" 2>/dev/null || cp "$TMP/out/base.apk" "$TMP/out/split_config.x86_64.apk"
    return 0
}

# Auto = rbxoffsets (the only accessible no-account mirror that currently
# provides x86_64). APKPure can be forced explicitly with --source apkpure.
[[ "$SOURCE" == "auto" ]] && SOURCE="rbxoffsets"

if [[ "$SOURCE" == "rbxoffsets" ]]; then
    meta="$(rbx_meta 2>/dev/null)" || { log "rbxoffsets: metadata request failed (offline?)"; exit 2; }
    read -r ver vcode sha kind url size <<<"$meta"
    [[ -n "$ver" && -n "$url" && -n "$sha" ]] || { log "rbxoffsets: incomplete metadata"; exit 2; }
    [[ "$kind" == "apk" ]] || { log "rbxoffsets: unsupported kind '$kind' (expected apk)"; exit 2; }

    cur="$(installed_version)"
    if [[ -n "$cur" && -f "$TARGET_DIR/split_config.x86_64.apk" ]]; then
        if version_ge "$cur" "$ver"; then
            if [[ "$cur" == "$ver" ]]; then
                log "installed APK $cur is up to date (source latest: $ver)"
            else
                log "installed APK $cur is newer than mirror latest $ver; keeping installed version"
            fi
            exit 0
        fi
        log "update available: installed $cur -> $ver"
        if [[ "$CHECK_ONLY" == 1 ]]; then exit 10; fi
    else
        if [[ "$CHECK_ONLY" == 1 ]]; then
            log "no valid APK installed; update needed"
            exit 10
        fi
        log "no valid APK installed; installing $ver"
    fi

    # Never install a build older than the minimum tested/supported release.
    if ! version_ge "$ver" "$MIN_SUPPORTED_VERSION"; then
        log "ERROR: latest no-account x86_64 source is $ver, older than minimum supported $MIN_SUPPORTED_VERSION"
        log "refusing to install it (provide official Roblox 2.745+ x86_64 APKs manually)"
        exit 3
    fi

    mkdir -p "$TMP/out"
    log "rbxoffsets version: $ver (versionCode $vcode, kind $kind, ${size:-?} bytes)"
    log "downloading universal APK..."
    curl -fsSL --max-time 600 -A "$UA" -o "$TMP/out/base.apk" "$url" || die "rbxoffsets: download failed"
    got="$(sha256sum "$TMP/out/base.apk" | cut -d' ' -f1)"
    [[ "${got,,}" == "${sha,,}" ]] || die "SHA-256 mismatch: got $got, expected $sha"
    log "SHA-256 matches source metadata: $got"
    verify_apk "$TMP/out/base.apk" "$ver"
    ln -f "$TMP/out/base.apk" "$TMP/out/split_config.x86_64.apk" 2>/dev/null || cp "$TMP/out/base.apk" "$TMP/out/split_config.x86_64.apk"
else
    if [[ "$CHECK_ONLY" == 1 ]]; then
        die "--check-only is only supported with the rbxoffsets source"
    fi
    try_apkpure || die "APKPure source failed"
fi

mkdir -p "$TARGET_DIR"
rm -rf "$TMP/out/split_config.x86_64.apk"
install -m 644 "$TMP/out/base.apk" "$TARGET_DIR/base.apk"
if [[ -f "$TMP/out/split_config.x86_64.apk" ]]; then
    install -m 644 "$TMP/out/split_config.x86_64.apk" "$TARGET_DIR/split_config.x86_64.apk"
else
    # For the universal rbxoffsets APK: reuse the same file as split.
    ln -f "$TARGET_DIR/base.apk" "$TARGET_DIR/split_config.x86_64.apk" 2>/dev/null || cp -f "$TARGET_DIR/base.apk" "$TARGET_DIR/split_config.x86_64.apk"
fi
log "installed APKs in $TARGET_DIR"

if [[ "$DO_PREPARE" == 1 ]]; then
    log "running scripts/prepare.sh (forced extraction of the installed APK)..."
    R4L_APK_DIR="$TARGET_DIR" R4L_PREPARE_FORCE=1 "$ROOT_DIR/scripts/prepare.sh"
fi
