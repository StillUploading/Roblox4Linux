# Roblox4Linux (`r4l`)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/brand/r4l-horizontal-on-dark-2048.png">
    <img src="images/brand/r4l-horizontal-2048.png" alt="Roblox4Linux (r4l) logo" width="560">
  </picture>
</p>


**Experimental Linux x86_64 runtime for the official Roblox Android x86_64 client** — no Wine, no Android emulator, no VM, and no ARM translation.

The Roblox Windows client cannot run under Wine (Hyperion/Byfron), but Roblox publishes an Android APK containing a native x86_64 ELF (`libroblox.so`). Roblox4Linux implements, in Rust and C, the minimal Android userspace that this binary needs on top of the Linux kernel.

> **Project status: working prototype, not a finished product.** Verified on a test machine: APK loading (572,199 relocations), Roblox Home menu, and direct join of an experience up to `onGameLoaded()`. See [Status](#status) and [Known limitations](#known-limitations).

[Version française](README-FR.md)

## Status

Verified locally (code + real runs, not just documentation):

- `cargo build --release`, `cargo test --workspace`, `r4l selftest` and `scripts/preflight.sh` pass.
- Official APK signature checked; `libroblox.so` maps and applies 572,199 relocations with 0 ignored; 206 imports resolved by the shim, 400 by the host, 32 left as stubs.
- The Roblox Home menu renders and becomes interactive through EGL/GLESv2 on Mesa/X11.
- Direct launch of an experience (`R4L_START_GAME=1 R4L_PLACE_ID=1818`) reaches `onGameLoaded()` and exits cleanly.
- Keyboard/mouse capture, text input, ALSA audio and fullscreen/resize are implemented (see `docs/journal.md` for the development log).

Still incomplete:

- Large embedded flag payload (~27,929 flags, 1.7 MB) not yet reduced to the strict minimum.
- 32 unimplemented NDK symbols: 23 `AMedia*` (MediaCodec/MediaFormat), 7 `AImage*`, 2 misc. Video/image decoding through Android media APIs is not available.
- No automated gameplay/UI integration tests; only the hash unit tests and the loader selftest are automated.
- No Flatpak packaging and no complete/automated benchmark suite yet.

## To fix

Known bugs and missing pieces, roughly in order of user impact:

- [x] ~~**Session lost on exit**: users had to sign in again on every launch because cookies refreshed by the engine were never written back.~~ Fixed: periodic and on-exit export to `~/.local/share/roblox4linux/cookies` (see journal §11.17).
- [x] ~~**Settings are not saved**: graphics settings and mouse sensitivity reset on every launch instead of persisting between sessions.~~ Engine `files/` is now persisted under `~/.local/share/roblox4linux/files` and linked to `/tmp/r4l/files`, so settings survive `/tmp` cleanup and reboots.
- [ ] **Cache fragility**: a stale `/tmp/r4l/cache` can trigger a SIGFPE; `scripts/play.sh` works around it by wiping the cache on each start.
- [ ] **Media APIs are stubs**: `AMediaCodec*` / `AImage*` decoding is not implemented (no Android media playback).
- [ ] **Oversized embedded flags**: the full client flag payload (~1.7 MB) is embedded and should be reduced (a reduction to 875 flags was reverted: UI/game regressions).
- [x] ~~**Stray directories**: the engine creates empty `ContentProvider_<id>` folders in the working directory.~~ Not observed anymore: they are created under the cache directory (`cache/ContentProvider_<id>`), removed with the cache on each launch.
- [ ] **Limited automated tests**: no automated UI/gameplay/rejoin tests yet.
- [ ] **Packaging and benchmarks**: Flatpak packaging and the complete/automated benchmark suite are not done (`scripts/bench.sh` and `scripts/bench_parse.py` exist).

## How it works

```
                 ┌──────────────────────────── Linux x86_64 ───────────────────────────┐
 APK Roblox ──▶  │  r4l (CLI)                                                           │
 (user-provided) │   ├─ APK verification (SHA-256 + Roblox signature)                   │
                 │   ├─ ELF64 loader (PT_LOAD, APS2 relocations, constructors)          │
                 │   ├─ bionic/NDK shim (libc, libm, libdl, liblog, ALooper, AAsset…)  │
                 │   ├─ x86_64 ELF loader + JNI bridge (JavaVM/JNIEnv simulated)       │
                 │   ├─ EGL/GLESv2 bridge → Mesa/X11 window (input, fullscreen, resize)│
                 │   ├─ OpenSL ES/AAudio → ALSA audio                                   │
                 │   └─ Roblox engine (libroblox.so) run in-process                    │
                 └──────────────────────────────────────────────────────────────────────┘
```

The Roblox engine is loaded as a shared object and driven through simulated Android `Activity`, JNI and NDK interfaces. The JVM is not imported: `JNI_OnLoad` receives a minimal `JavaVM*`/`JNIEnv*` implemented in Rust. No Roblox binary is modified and no anti-cheat or integrity mechanism is bypassed.

## Requirements

- Linux **x86_64**, kernel ≥ 5.11, CPU with SSE4.2 (AVX recommended), X11 display.
- Mesa with EGL/GLESv2 (OpenGL ES) support; ALSA (`libasound2`).
- Build tools: Rust/Cargo (edition 2021), `gcc`, `ar`.
- Utilities: `apksigner` (Android build-tools), `unzip`, `sha256sum`, `curl`, `python3`, `strings` (`binutils`), `bash`.
- Optional: `gamemoderun`, `mangohud`, `flatpak` for benchmarks/performance.

Example on Debian/Ubuntu:

```bash
sudo apt-get install -y build-essential cargo apksigner unzip \
  curl python3 binutils pkg-config libasound2 \
  mesa-utils libegl1 libgles2
```

## Installing the official Roblox APKs

**No APK is distributed in this repository.** You must provide or download the official Roblox Android x86_64 APKs yourself.

### Automatic installation (no account)

```bash
./scripts/install.sh
```

The script queries a public no-account source (`rbxoffsets`) for the latest available x86_64 version, compares it with the installed APKs and **downloads nothing if the installed version is up to date or newer**. If an update is needed, it downloads the universal APK and verifies:

- **SHA-256** against the source metadata;
- the **Roblox Corporation signature** with `apksigner`;
- the `com.roblox.client` package and version;
- the presence of `lib/x86_64/libroblox.so`.

It then installs the APKs in `./apk/` (or `~/.local/share/roblox4linux/apk/`) and forces `scripts/prepare.sh` to extract `libroblox.so` and the assets. It refuses any version older than `2.745.1142`.

Useful options: `--source apkpure|rbxoffsets|auto`, `--dir <folder>`, `--no-prepare`, `--check-only`. `--source auto` uses `rbxoffsets`; `apkpure` can be forced, but its XAPK currently has no x86_64 split.

`scripts/play.sh` performs this check on every launch: if APKs are missing or a newer version is available it runs `scripts/install.sh`; if everything is up to date it starts directly. Offline, it warns and continues with the existing APKs.

### Manual installation

Tested version: Roblox **2.745.1142**, versionCode **20136**:

| File | SHA-256 |
|---|---|
| `apk/base.apk` | `fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a` |
| `apk/split_config.x86_64.apk` | `51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb` |

Expected signing certificate (Roblox Corporation), SHA-256:

`2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a`

- From a device where Roblox is installed from Google Play, pull the split APKs with `adb` (`adb shell pm path com.roblox.client`, then `adb pull`), keeping `base.apk` and `split_config.x86_64.apk`.
- Or download an official bundle from a mirror (APKMirror, etc.) and extract `base.apk` and `split_config.x86_64.apk` from the `.apkm` (ZIP archive; `scripts/prepare.sh` can also unpack it automatically).

Place the files in `./apk/`, point `R4L_APK_DIR` to their folder, or put them in `~/.local/share/roblox4linux/apk/`.

`scripts/prepare.sh` verifies the Roblox signature of both files and refuses any APK signed by another certificate. Do not redistribute the APKs; respect the Roblox Terms of Use.

## Build and run

```bash
cargo build --release
./target/release/r4l selftest     # loader selftest
./scripts/preflight.sh            # host + tool + APK signature checks
./scripts/play.sh                 # opens the Roblox Home menu until you close the window
./scripts/play.sh 1818            # join an experience (here place 1818) until you close the window
./scripts/play.sh 1818 60         # join place 1818 for 60 s, then clean exit
```

`scripts/play.sh` automatically builds `r4l` (`cargo build --release`) if the binary is missing, checks the APKs on launch (and runs `scripts/install.sh` when needed), then runs `scripts/prepare.sh` automatically if `libroblox.so` or the assets are missing. Default work directory: `/tmp/r4l` (override with `R4L_ROOT`). The launcher clears `cache/` and `external/` before each run. `files/` (settings, persistent storage) is kept in `~/.local/share/roblox4linux/files` and linked from `/tmp/r4l/files`, so it survives `/tmp` cleanup and reboots. `R4L_RESET=1` also resets this persistent folder. By default there is no timeout: the runtime exits cleanly when you close the player window.

### Logging in

Sign in **directly in the Roblox interface** on the first `scripts/play.sh` launch (the client's own login screen). No external tool is needed.

The session is persisted automatically: `r4l` periodically exports engine-refreshed cookies (including `.ROBLOSECURITY`) to `R4L_COOKIE_FILE` (default `~/.local/share/roblox4linux/cookies`, outside `/tmp` so they survive reboots) and injects them again on the next launch. Never commit or share this file.

![Quick Sign-In button highlighted on the Roblox login page](images/quick-sign-in.png)

On the Roblox login page, click the highlighted **Quick Sign-In** button and follow the instructions shown on your other signed-in device. You can also select the sample image above to view it at full size.

Direct runtime invocation:

```bash
R4L_START_GAME=1 R4L_PLACE_ID=1818 R4L_HOLD=30 \
  ./target/release/r4l run /tmp/r4l/libroblox.so
```

## Commands

| Command | Purpose |
|---|---|
| `r4l verify <apk>...` | SHA-256, ABI, `.so` entries and signing block of an APK |
| `r4l inspect <lib.so>` | ELF summary: `DT_NEEDED`, exports, imports, relocations |
| `r4l load <lib.so>` | Map the library, apply relocations, resolve symbols (no execution) |
| `r4l symbols <lib.so>` | List `host/shims/stub` resolution per symbol |
| `r4l jni <lib.so>` | Run ELF constructors then `JNI_OnLoad` in a child process |
| `r4l run <lib.so>` | Run the full GameActivity initialization and the runtime loop |
| `r4l report [dir]` | Verify APKs and report loading/gap statistics |
| `r4l selftest` | Build, load and call a small test `.so` |

## Useful environment variables

| Variable | Default | Role |
|---|---|---|
| `R4L_ROOT` | `/tmp/r4l` | Temporary launcher work directory (`libroblox.so`, assets, cache); persistent cookies and `files/` live in `~/.local/share/roblox4linux/` |
| `R4L_APK_DIR` | `./apk` or `~/.local/share/roblox4linux/apk` | Where the official APKs live |
| `R4L_COOKIE_FILE` | `~/.local/share/roblox4linux/cookies` | Engine session cookies, exported and re-injected automatically by `r4l` |
| `R4L_HOLD` | unset | Optional number of seconds before clean exit; when unset, the runtime runs until the player window is closed |
| `R4L_START_GAME` / `R4L_PLACE_ID` | unset / `1818` | Join an experience directly |
| `R4L_USER_ID` | `0` | Roblox user id passed to `StartGameParams` (set it to your account id if needed) |
| `R4L_FULLSCREEN` | enabled | Set to `0` to start windowed (F11 toggles fullscreen) |
| `R4L_DATA_DIR` / `R4L_OBB_DIR` | `/tmp/r4l/files` / `/tmp/r4l/obb` | Android data/obb directories exposed to the engine |
| `R4L_ASSET_DIRS` | extracted assets | Override the asset search path |

Other debug variables (`R4L_LOG_BASE`, `R4L_JNI_NOFORK`, `R4L_GFX_DEBUG`, `R4L_INPUT_DEBUG`, `R4L_TEXT_DEBUG`, `R4L_MEM_DEBUG`, `R4L_LEAVE_FIX`, …) are documented in the source.

## Project layout

```
crates/r4l-core/      Rust core: APK/ELF parsing, loader, JNI bridge, stubs, host table
  src/jni.rs          simulated JavaVM/JNIEnv, Android lifecycle, runtime pump
  src/loader.rs       ELF mapping/relocations/symbol resolution
  src/apk.rs          ZIP/APK parsing and integrity checks
  shim/bionic_shim.c  bionic/NDK shim (ALooper, AAsset, ANativeWindow, libc…)
  shim/egl_gles_shim.c EGL/GLESv2 → Mesa/X11 bridge, X11 input
  shim/audio_shim.c   OpenSL ES/AAudio → ALSA
crates/r4l-cli/       `r4l` command-line binary
scripts/              prepare.sh, install.sh, play.sh, preflight.sh, benchmark scripts
config/               embedded Roblox client flags
docs/                 architecture decision record, roadmap, development journal, reports
images/brand/         r4l logos (transparent PNGs) and images/web/ (favicons, web icons)
apk/                  place the official APKs here (ignored by git)
```

## Known limitations and caveats

- **Media APIs are stubs**: `AMediaCodec*`/`AImage*` are not implemented; video playback through Android media codecs is not available.
- **Cache fragility**: starting the engine with a stale `/tmp/r4l/cache` can cause a SIGFPE; `scripts/play.sh` wipes the cache on every launch. This is a workaround, not a root-cause fix.
- **Working directory**: the Roblox engine may create empty `ContentProvider_<id>` directories in the current working directory (the launcher `cd`s into the repository). They are harmless and git-ignored.
- **Session**: sign-in happens in the Roblox interface; session cookies are written to `~/.local/share/roblox4linux/cookies` (mode 600; the legacy `/tmp/r4l/cookies` path is still read as a fallback). Do not commit or share this file.
- **Flags**: the full client flag payload is embedded in the binary (`config/flags_full_phase0.json`); can be overridden with `R4L_CLIENT_SETTINGS_FILE`.
- **Testing**: automated coverage is limited to hash tests and the loader selftest; UI/rendering/input/rejoin scenarios are currently validated manually.
- **Not implemented yet**: Flatpak packaging (M7), benchmark suite, media decoding, large-scale soak/stability validation.

## Legal and disclaimer

- This project is **not affiliated with or endorsed by Roblox Corporation**.
- No APK or Roblox binary is distributed here; users must obtain the official APKs themselves. Do not redistribute them.
- The runtime does not patch the Roblox binary, does not bypass anti-cheat/integrity checks and does not redistribute third-party binaries.
- Roblox Terms of Use apply; use at your own risk. The project is independent of Sober/VinegarHQ (no Sober files, paths or services are required at runtime).
- Source code is licensed under the **Apache License 2.0** — see [LICENSE](LICENSE). This license covers the original code of this project only, not Roblox binaries, assets, APKs or trademarks.
