# Journal d'exécution — Roblox4Linux

- **Date** : 2026-12-21
- **Machine** : machine de test x86_64, Debian 13 (trixie), noyau 6.12, X11
- **CPU** : x86_64 (SSE4.2, AVX2) — **GPU** : Intel (Mesa, Vulkan 1.4)
- **Approche** : runtime *from scratch* (référence `Z3ki/sober-oss`)
- **État global** : **PARTIEL** — jalons M1, M2 et M3 terminés et vérifiés (2026-12-21) : `initializeNativeCode`, `onStartNative`, `onResumeNative`, `onSurfaceCreatedNative`, `onSurfaceChangedNative`, `onSurfaceRedrawNeededNative` s'exécutent sans crash ; aucun rendu EGL/GLES n'est encore produit (M4–M7 restent à faire)

---

## 1. Analyse de l'existant (avant toute écriture)

| Constat | Valeur |
|---|---|
| Sober installé | Flatpak `org.vinegarhq.Sober` 1.8.0, runtime GNOME 51, binaires `sober`, `sober_services`, `libloader.so`, `libbadcpu.so` |
| Config Sober | `graphics_optimization_mode: balanced`, `use_opengl: false`, `enable_gamemode: true` (mais `gamemode` **absent** de l'hôte → no-op) |
| Gouverneur CPU | `powersave` (pas de `powerprofilesctl`) |
| APK en cache | `~/.var/app/org.vinegarhq.Sober/data/sober/packages/x86_64/com.roblox.client/` : `base.apk` 99,7 Mo, `split_config.x86_64.apk` 51,2 Mo |
| `libroblox.so` | 111,1 Mo, ELF64 x86_64, 10 `DT_NEEDED` bionic, `JNI_OnLoad` exporté |
| État de l'art 2026 | Wine + Hyperion = impasse ; support ARM de Sober abandonné (sept. 2026) ; `sober-oss` = documentation d'ingénierie inverse (pas de runtime fonctionnel) |

Décision consignée dans `docs/ADR-0001-architecture.md` : client **Android x86_64** + runtime de compatibilité Android natif Rust + Vulkan hôte.

## 2. Environnement & dépendances

Installation des dépendances (Debian/Ubuntu) :

```bash
sudo apt-get update -qq && sudo apt-get install -y -qq \
  apksigner gamemode mangohud vulkan-tools mesa-utils libvulkan-dev \
  patchelf strace gdb zram-tools earlyoom power-profiles-daemon flatpak-builder
```

→ **OK** (`APT_DONE`). Déjà présents : `rustc/cargo 1.100.0`, `gcc 14.2`, `python3 3.13`, `bwrap`, `flatpak 1.16.6`.

Non fait (volontairement, pour ne pas modifier l'état de la session graphique sans accord) : activation de `gamemoded`, profil `performance`, zram, `earlyoom`.

## 3. Fichiers créés / modifiés

| Fichier | Contenu |
|---|---|
| `Cargo.toml`, `Makefile` | workspace Rust, cibles `build/test/report/preflight/clean` |
| `crates/r4l-core/src/hash.rs` | SHA-256 + CRC32 sans dépendance (+ 2 tests vecteurs) |
| `crates/r4l-core/src/apk.rs` | lecture ZIP via EOCD/répertoire central, détection bloc de signature, extraction stockée/deflate, CRC, `verify()` |
| `crates/r4l-core/src/elf.rs` | parseur ELF64 x86_64 par **program headers** (PT_LOAD, PT_DYNAMIC, DT_NEEDED, .dynsym, RELA/JMPREL) |
| `crates/r4l-core/src/loader.rs` | mmap des segments, `.bss`, relocations `RELATIVE/64/GLOB_DAT/JUMP_SLOT`, résolution `dlsym(RTLD_DEFAULT)` + `libm` global + stub unique, `call_i32` |
| `crates/r4l-core/src/bionic.rs` | liste des 10 libs bionic, classification des symboles en familles |
| `crates/r4l-cli/src/main.rs` | binaire `r4l` : `verify`, `inspect`, `load`, `report`, `selftest` |
| `scripts/preflight.sh` | contrôle hôte + outils + hash/certificat APK épinglés + selftest |
| `scripts/bench.sh`, `scripts/bench_parse.py` | baseline Sober sous MangoHud + calcul avg FPS, 1% low, p99 frametime |
| `docs/ADR-0001-architecture.md`, `docs/roadmap.md` | décision d'architecture + jalons M1–M7 avec go/no-go |
| `docs/gap-report.txt`, `docs/preflight-output.txt` | sorties brutes des commandes de validation |
| `README.md` | présentation, arborescence, cadre légal |

Aucun fichier préexistant n'a été modifié ou supprimé ; l'APK de Sober n'a pas été touché.

## 4. Erreurs rencontrées et résolutions

| # | Erreur | Résolution |
|---|---|---|
| 4 | `edit` en échec : `Found 2 matches` | Ajout de contexte englobant pour rendre `oldString` unique |
| 5 | 1er rapport : **71** stubs « autre » dont ~55 fonctions `libm` | `libm.so.6` n'était pas dans le namespace global (`dlopen(..., RTLD_GLOBAL)` dans le chargeur) → **15** stubs « autre » |
| 6 | 4 avertissements compilateur (import inutilisé, motif en double, code mort, cast de fonction) | Corrigés, build sans avertissement |

## 5. Métriques M1 (mesurées)

### Intégrité
| Élément | Valeur |
|---|---|
| `base.apk` SHA-256 | `fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a` |
| `split_config.x86_64.apk` SHA-256 | `51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb` |
| Signature (v3) | `CN=Roblox Corporation, OU=GameEngine, O=Roblox Corporation` — cert SHA-256 `2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a` (minSdk 33) ; signataire legacy `CN=Matt Critelli` SHA-256 `44932ea3…` (minSdk 24–32) |
| `libroblox.so` SHA-256 | `8afce3e695d08fe830d7857752c459de9a06c97390c7365a6660827e5d072e78` |

### Analyse statique de `libroblox.so`
| Métrique | Valeur |
|---|---|
| `DT_NEEDED` | 10 : `libandroid, liblog, libOpenMAXAL, libmediandk, libGLESv2, libEGL, libOpenSLES, libdl, libm, libc` |
| Exports / imports / relocations | **595 / 587 / 554** |
| `JNI_OnLoad` | exporté ✅ |
| Imports JNI (`JNI*`) | 0 (la JVM arrive par `JNI_OnLoad`) |

### Chargement réel (`r4l report`)
| Métrique | Valeur |
|---|---|
| Segments mappés | span `0x7ebf000` (~126,7 Mo) |
| Relocations appliquées | **554 / 554**, 0 ignorée |
| Symboles résolus sur l'hôte | **384** |
| Symboles → stub (écart à combler) | **170** |

Décomposition des 170 stubs : GLES **72**, EGL **17**, NDK **55** (AMedia 22, AConfiguration 9, ALooper 7, AAsset 6, AImage 6, ANativeWindow 5), autre **15** (`AHardwareBuffer_acquire/release`, `Java_com_roblox_client_purchase_IAPPurchaseManager_nativeFinishPaymentsProtocolPurchaseWithReturn`, `ZSTD_trace_*` ×4, `__FD_*_chk` ×3, `__gcov_*` ×2, `__gnu_strerror_r`, `__write_chk`, `android_set_abort_message`), libc:misc **5**, log **4**, props **1**, errno **1**.

### Validation fonctionnelle
- `cargo test --workspace` : **2/2** (SHA-256 « abc », CRC32 « 123456789 »).
- `r4l selftest` : `.so` compilé avec gcc → 8 relocations, 2 symboles hôte (`puts`…), 3 stubs ; `r4l_hello()` appelé → sortie `hello from r4l selftest .so`, code 0.
- `scripts/preflight.sh` : **0 échec** (hôte, outils, hash, signature, selftest).

## 6. Ce qui n'est pas fait

- Le runtime **n'exécute pas** `libroblox.so` : pas de table bionic figée, pas de JNI (`JavaVM`), pas d'EGL/GLES, pas de boucle d'événements, pas d'audio, pas de réseau/auth (jalons M2–M6).
- Les 384 résolutions `dlsym` sont un mécanisme de prototypage, pas une base de production.
- Baseline FPS de Sober non mesurée (nécessite une session de jeu interactive) ; l'outillage est prêt (`scripts/bench.sh`, `scripts/bench_parse.py`, MangoHud + gamemode installés).
- Réglages système non appliqués (gamemode actif, gouverneur `performance`, zram).

## 7. Reproduire

```bash
cd Roblox4Linux
cargo build --release
cargo test --workspace
./target/release/r4l selftest
./target/release/r4l report > docs/gap-report.txt
./scripts/preflight.sh
```


---

## 8. Jalon M2 — shim bionic, relocations APS2, constructeurs ELF et `JNI_OnLoad`

### 8.1 Travaux réalisés

| Étape | Action | Critère de validation | Résultat |
|---|---|---|---|
| Table hôte figée | `scripts/gen_host_table.py` génère `crates/r4l-core/src/host_table.rs` (400 symboles triés) ; le chargeur ne fait plus de `dlsym` sauvage hors table | `r4l load` ne résout que par shim → hôte gelé → stub | OK (417 résolutions par relocation via hôte) |
| Shim bionic C | `shim/bionic_shim.c` compilé en `libr4lshim.a` par `build.rs` : logs `liblog`, `__system_property_get`, fortify `*_chk`, `__errno`, `__gnu_strerror_r`, `AHardwareBuffer_*`, hooks ZSTD/gcov, stub IAP, `sysconf` bionic, pont stdio `__sF`, données `AMEDIAFORMAT_KEY_*` et `__stack_chk_guard` | 0 warning `cargo build` ; 71 résolutions via shim | OK |
| Relocations Android | Décodeur `DT_ANDROID_RELA` (APS2, SLEB128 groupé) dans `elf.rs` | `libroblox.so` : 572 199 relocations appliquées, 0 ignorée | OK |
| Constructeurs ELF | Lecture `DT_INIT`/`DT_INIT_ARRAY`/`DT_INIT_ARRAYSZ`, `init_functions()` + `run_init()` | 2 485 constructeurs exécutés sans crash | OK |
| Pont JNI | `jni.rs` : tables `JNIEnv` (251 entrées) et `JavaVM` (8 entrées), appels `FindClass`/`Get*MethodID`/`RegisterNatives` instrumentés ; `run_jni_onload()` dans un processus fils, résultat complet transmis par tube | `r4l jni` : `JNI_OnLoad` retourne `0x00010006` (`JNI_VERSION_1_6`), signal 0, code de sortie CLI 0 | OK |

Détail des résolutions (dernier `r4l load /tmp/r4l/libroblox.so`) : **71 via shim**, **417 via hôte**, **151 relocations → 150 stubs uniques** (contre 170 au jalon M1).
Familles restantes : GLES 74, NDK:AMedia 23, EGL 17, NDK:AConfiguration 9, NDK:AImage 7, NDK:ALooper 7, NDK:AAsset 6, NDK:ANativeWindow 5, libc:misc 2 (symboles faibles `__start/__stop_ls_rbx_dyninit1`).

### 8.2 Erreurs rencontrées et résolutions

| # | Erreur / symptôme | Cause racine | Résolution |
|---|---|---|---|
| 1 | Crash `abort()` dans l'allocateur mimalloc au constructeur #1 ; `1ab1f28`/`1ab3a23` renvoyaient NULL | `libroblox.so` lit la taille de page via `sysconf(0x27)` (constante **bionic** `_SC_PAGESIZE`). Sous glibc, `sysconf(0x27)` = 1000 (≠ 4096), d'où tailles/alignements incohérents et échec d'allocation | Ajout de `r4l_sysconf()` traduisant les codes `_SC_*` bionic → glibc (table `bits/sysconf.h` bionic) ; enregistré sous `sysconf` dans `stubs.rs`. Les 2 485 constructeurs s'exécutent alors |
| 2 | `Fatal error: glibc detected an invalid stdio handle` à la sortie de `JNI_OnLoad` | `libroblox.so` importe `__sF` (ancien tableau bionic `FILE __sF[3]`, `struct __sFILE` = 152 octets LP64). `__sF` n'étant pas dans le shim, il était résolu en stub et le pointeur de code était passé à `fwrite`/`fflush` de glibc | Faux tableau `r4l_sF[3][152]` exporté comme `__sF` + pont stdio : 24 fonctions importées (`fwrite`, `fflush`, `fprintf`, `vfprintf`, `fscanf`, `fread`, `setvbuf`, `fseek`…) traduisent `&r4l_sF[i]` vers `stdin/stdout/stderr` glibc ; `__fwrite_chk`/`__fread_chk` alignés sur la signature bionic |
| 3 | `JNI_OnLoad` signalé en échec (`exit_code: 6`) alors qu'il réussissait | La valeur de retour `0x00010006` était tronquée à `& 0xff` dans le processus fils (→ 6) ; le CLI la comparait à 0 | Passage d'un tube `pipe()` : le fils écrit le `i32` complet, le parent calcule `ok` (`0x00010001..0x00010006`) ; `r4l jni` retourne 0 |
| 4 | 10 symboles `AMEDIAFORMAT_KEY_*` en stub | Ce sont des **variables** `extern const char*` de `libmediandk`, pas des fonctions ; un stub code donnait un pointeur invalide | Définis comme objets de données dans le shim (valeurs AOSP : `"mime"`, `"width"`…) et résolus comme data symbols ; ajout de `__stack_chk_guard` (canari de données, absent de glibc) |
| 5 | Test temporaire `crates/r4l-core/tests/probe.rs` dépendant de `/tmp/r4l/libroblox.so` | Artefact de débogage | Supprimé ; `cargo test --workspace` reste 2/2 |

### 8.3 Métriques M2 (mesurées)

| Métrique | Valeur |
|---|---|
| `cargo test --workspace` | **2/2** OK, 0 warning |
| `r4l selftest` | OK (8 relocations, `r4l_hello()` → 0) |
| Relocations `libroblox.so` | **572 199 / 572 199** appliquées, 0 ignorée |
| Constructeurs ELF exécutés | **2 485** |
| Résolutions | 71 shim, 417 hôte, 150 stubs uniques |
| `r4l jni` | `JNI_OnLoad` → `0x00010006` (JNI_VERSION_1_6), signal 0, rc 0 |
| Journal moteur via `liblog` | `[JNIMain] TelemetryProtocol::setProcessTimeOverride`, `DeviceStaticParams is null.` (les callbacks Java `CallStatic*` sont encore des stubs → 0) |
| `scripts/preflight.sh` | 0 échec (`docs/preflight-output.txt`) |

### 8.4 Ce qui reste (M3+)

- `JNIEnv` : implémenter `CallStaticObjectMethod`/`CallStaticVoidMethod`/`CallStaticLongMethod`/`CallStaticIntMethod`/`CallObjectMethod`, `NewObject`, `NewStringUTF`/`GetStringUTFChars` réels, `New*Array`/`Get*ArrayElements` ; simuler les classes Java appelées par le moteur (locale, user, `DeviceStaticParams`, flags, `MediaCodecInfoUtils`) pour que `JNI_OnLoad` reçoive des valeurs non nulles.
- Déclencher l'init réelle du client (méthodes natives `MainGameActivity`/`GameActivity_initializeNativeCode`/`NativeGLInterface`) dans l'ordre attendu par la couche Java.
- Implémenter les 150 stubs restants : EGL/GLES → OpenGL desktop puis Vulkan (M4), `AAsset`/`ALooper`/`AConfiguration`/`ANativeWindow`/`AImage`/`AMediaCodec` (M5), audio OpenSL ES, entrée, réseau/auth (M6).
- Baseline FPS Sober toujours non mesurée (session de jeu interactive requise).

### 8.5 Reproduire M2

```bash
cd Roblox4Linux
cargo build --release
cargo test --workspace
./target/release/r4l selftest
./target/release/r4l load  /tmp/r4l/libroblox.so
./target/release/r4l jni   /tmp/r4l/libroblox.so
./target/release/r4l report > docs/gap-report.txt
./scripts/preflight.sh > docs/preflight-output.txt
```


## 9. Jalon M3 — runtime Android natif, JNI étendu et démarrage de `libroblox.so`

### 9.1 Travaux réalisés

| Étape | Action | Critère de validation | Résultat |
|---|---|---|---|
| NDK de base (C) | `shim/bionic_shim.c` : `ALooper_*` (looper TLS, pipe de réveil, `pollOnce`/`pollAll`, `addFd`/`removeFd`), `AAssetManager_fromJava`/`AAsset_*` (lecture depuis `R4L_ASSET_DIRS`, défaut `/tmp/r4l/assets`), `AConfiguration_*` (1280×720, en/US, densité 320, SDK 33), `ANativeWindow_*` (fenêtre statique 1280×720, `ANativeWindow_fromSurface`) | `r4l:ndk` logue `ALooper_addFd`, `ALooper_prepare`, `AConfiguration_fromAssetManager`, `ANativeWindow_fromSurface` pendant l'init | OK |
| Shim pthread bionic | `pthread_attr_t` bionic (56 octets) + `pthread_create`/`pthread_attr_*`/`pthread_getattr_np` traduits vers glibc ; 16 symboles enregistrés dans `stubs.rs` | Le thread « Main » créé par `libroblox` démarre ; `getattr_np -> base=… size=8388608` | OK |
| Assets | Extraction des 599 fichiers de `base.apk` vers `/tmp/r4l/assets` (88,7 Mo) pour `AAsset` | `AAsset_read` opérationnel | OK |
| Pont JNI étendu | `jni.rs` : `FindClass`/`GetObjectClass` nommés, `Get[Static]MethodID`/`Get[Static]FieldID` avec métadonnées, `NewStringUTF`/`GetStringUTFChars`/`GetStringUTFLength`/`GetStringLength`, `NewObject`, `Call[Static]{Object,Void,Boolean,Int,Long,Float,Double}Method[V|A]`, getters/setters d'instances et de champs statiques, `RegisterNatives` (table `NATIVES`, `native_ptr`), valeurs simulées (locale `en_US`, utilisateur `Guest`, `DeviceStaticParams` : Android 13, `Roblox4Linux`, 2.700.0, `release`, `cpu64Bit=1`) | `onStartNative` lit `Configuration.getLocales`, `LocaleList.size`, `Resources.getDisplayMetrics`, `GameActivity.getNativeHelper`, `GameActivity.bootstrapTheApp` | OK |
| Enchaînement de l'init | `r4l run <so>` : constructeurs → `JNI_OnLoad` → `initializeNativeCode` → `onStartNative` → `onResumeNative` → `onSurfaceCreatedNative` → `onSurfaceChangedNative` → `onSurfaceRedrawNeededNative` (surface factice `android/view/Surface`) | Sortie `completed=true, signal=0`, pointeur `GameActivity*` non nul | OK |

### 9.2 Erreurs rencontrées et résolutions

| # | Erreur / symptôme | Cause racine | Résolution |
|---|---|---|---|
| 1 | `initializeNativeCode` renvoie 0 et logue « Unable to retrieve native ALooper » | `ALooper_forThread()` doit retourner un looper déjà préparé pour le thread UI, comme sur Android (le looper est créé par le framework avant l'appel natif) | `ALooper_forThread()` crée paresseusement un looper TLS si absent |
| 2 | **SIGSEGV par débordement de pile** dans `onStartNative` : récursion infinie de `0x68dadd2` (slot JNIEnv `+0x720` = `ExceptionCheck`) sur le thread « Main » | Roblox **enveloppe** la table `JNIEnv` : `0x68c0308` sauvegarde l'ancienne table dans un TLS par thread (`0x6e4ddc8`), construit une table de wrappers (TLS `0x6e4dde8`) et remplace `env->functions`. `ExceptionCheck` (`0x68dadd2`) hors fibre forwarde vers l'ancienne table. Or notre `GetEnv` renvoyait le **même** `JNIEnv` à tous les threads : le thread « Main » sauvegardait comme « ancienne table » la table de wrappers du thread principal → `0x68dadd2` se rappelait lui-même | `env_ptr()` rend désormais un `JNIEnv` **distinct par thread** (`thread_local! Cell<usize>`, objet `Interface` alloué par thread, table de fonctions commune). Chaque thread enveloppe sa propre copie, la table d'origine est bien sauvegardée et `ExceptionCheck` retombe sur `jni_exception_check` |
| 3 | `ALooper_pollOnce` bloquait / aucun événement | Looper factice sans source d'événements | Pipe de réveil interne + `ALooper_addFd` sur le fd de commande de `GameActivity` |

### 9.3 Métriques M3 (mesurées)

| Métrique | Valeur |
|---|---|
| `cargo test --workspace` | **2/2** OK |
| `r4l selftest` | OK |
| Relocations `libroblox.so` | 572 199 / 572 199 appliquées, 0 ignorée |
| Constructeurs ELF | 2 485 exécutés |
| Résolutions | **106 shim**, **409 hôte**, **124 → stub (123 uniques)** |
| Stubs restants | GLES 74, NDK 30 (`AImageReader`/`AImage` 7, `AMediaCodec`/`AMediaFormat` 23), EGL 17, libc:misc 2 |
| `r4l run /tmp/r4l/libroblox.so` | `initializeNativeCode -> 0x…5800 (completed=true, signal=0)` ; `onStartNative`, `onResumeNative`, `onSurfaceCreatedNative`, `onSurfaceChangedNative`, `onSurfaceRedrawNeededNative` terminés |
| Journal moteur | `[GameActivity] GameActivity_register`, `[GameActivity] SDK version: 33`, `TelemetryProtocol::setProcessTimeOverride: 1` |
| `scripts/preflight.sh` | 0 échec (`docs/preflight-output.txt`) |

### 9.4 Ce qui reste (M4+)

- Aucun appel EGL/GLES n'est encore émis : `onSurfaceCreatedNative`/`onSurfaceChangedNative` se contentent d'enregistrer la surface ; le démarrage du moteur de rendu est déclenché côté Java (`bootstrapTheApp` → `NativeHelper`, non simulé) ou par la boucle du thread « Main » qui attend des commandes/événements. Prochaine étape : identifier le point d'entrée natif qui lance la boucle de rendu (callback Java `NativeHelper`/`NativeGLJavaInterface` ou événement `ALooper`), puis implémenter EGL/GLESv2 (M4).
- 123 stubs uniques restants (EGL/GLES 91, NDK média 30, 2 symboles faibles).
- Monitoring/bancs : baseline Sober toujours non mesurée (session de jeu interactive requise).

### 9.5 Reproduire M3

```bash
cd Roblox4Linux
cargo build --release
./target/release/r4l run /tmp/r4l/libroblox.so
```

## 10. Jalon M4 — démarrage de la LuaApp, rendu EGL/GLES réel et première image

### 10.1 Travaux réalisés

| Étape | Action | Critère de validation | Résultat |
|---|---|---|---|
| Orchestration Java simulée | `activity_child` (dans `crates/r4l-core/src/jni.rs`) appelle désormais, dans l'ordre : `FlagJniInterface.nativeInitializeNativeFlags([])`, `nativeInitClientSettingsSigned`, `nativePostClientSettingsLoadedInitialization3`, `nativePassCurrentDisplayRefreshRate(60)`, `nativeUpdateAdapterInit`, `nativeGameGlobalInit`, `nativeAppBridgeV2InitWithParams`, `nativeAppBridgeV2StartAppWithParams`, **`nativeAppBridgeStartLuaAppDM`**, `nativeAppBridgeV2UpdateSurfaceAppWithPlatformParams`, `nativeAppBridgeV2StartGameWithParam`, `nativeAppBridgeV2ResumeGameWithPlatformParams`, `nativeAppBridgeV2UpdateSurfaceGameWithPlatformParams`, puis re-`onSurfaceChangedNative`/`onSurfaceRedrawNeededNative` et pompe `nativeCallMessagesFromMainThread` toutes les 16 ms pendant `R4L_HOLD` secondes | FLog : stages `Native` → `InitializedLuaApp` → `LuaApp` → `UGCGame`, `UgcExperienceController: join: initialized dm`, `submitStartGameTask: scrips are loaded` | OK |
| Dossier d'assets `rbxasset://` | `strace -f -e trace=openat,newfstatat,stat,access` a montré que le moteur résolvait `rbxasset://configs/...` en `/tmp/r4l/android/configs/...` puis `/tmp/r4l/assets/configs/...`. `PlatformParams.assetFolderPath` pointe maintenant vers `/tmp/r4l/assets/assets/content/` (disposition de l'APK) ; le moteur en déduit seul `setExtraAssetFolder /tmp/r4l/assets/assets/ExtraContent` | FLog : `setAssetFolder /tmp/r4l/assets/assets/content/`, `setExtraAssetFolder /tmp/r4l/assets/assets/ExtraContent` ; plus d'erreur `Unable to load rbxasset://configs/UniversalAppPatchConfig/...` | OK |
| Patchs DataModel vérifiés | Copie locale de `appData/OTAPatchBackups/` (4 fichiers `DataModelPatch_*` provenant de l'installation Sober locale, mêmes APK/hashes épinglés) vers `appData/` du workspace ; le moteur applique le patch en cache `UniversalApp 118593852151835.16813` et `InExperience 80471914653504.16720` | FLog : `applying patch from backup cache`, `deserializeAndVerifyPatch with blake3`, puis exécution des scripts `Hello world ...!` | OK |
| Pont EGL/GLESv2 → hôte | Nouveau `crates/r4l-core/shim/egl_gles_shim.c` compilé par `build.rs` avec `bionic_shim.c` : `dlopen("libEGL.so.1")`, `dlopen("libGLESv2.so.2")`, `dlopen("libX11.so.6")` ; fenêtre X11 1280×720 « Roblox4Linux » ; `eglGetDisplay(0)` → `eglGetPlatformDisplayEXT(EGL_PLATFORM_X11_KHR=0x31D5, display X11, NULL)` (repli `eglGetDisplay(display X11)`) ; wrappers `eglGetDisplay`, `eglInitialize`, `eglTerminate`, `eglCreateWindowSurface` (remplace l'`ANativeWindow*` par la fenêtre X11), `eglGetProcAddress`, `eglSwapBuffers` (compteur de frames/FPS) ; les 11 autres fonctions EGL et les 74 fonctions GLESv2 sont résolues directement dans les bibliothèques hôte via `r4l_gfx_lookup` (point d'entrée unique appelé en repli par `stubs::lookup` pour les noms `egl*`/`gl*`) | FLog : plus de `Mode 4 failed` ; GLES actif (`Mode 6` Vulkan refusé, non bloquant) ; `eglSwapBuffers` : frames 1 → 420+ à **60,3–61,6 FPS** (vsync), `err=0x3000` (EGL_SUCCESS) | OK |
| Première image | Capture X11 (`ffmpeg -f x11grab`) pendant un run `R4L_HOLD=9` | Image non noire dans la fenêtre Roblox4Linux dès ~2 s (2245 couleurs uniques, fond `(22,22,22)`, UI de chargement Roblox) | OK |
| Menu LuaApp par défaut | Le démarrage ne lance plus systématiquement une expérience factice : par défaut `activity_child` s'arrête à `StartLuaAppDM` + `UpdateSurfaceAppWithPlatformParams` (comme le vrai client). `R4L_START_GAME=1` (et `R4L_PLACE_ID`, défaut 1818) réactive `StartGameWithParam`/`ResumeGame`/`UpdateSurfaceGame` | Run par défaut : stages `Native` → `InitializedLuaApp` → `LuaApp`, UI menu Roblox rendue (2063–33124 couleurs uniques selon l'état), 55–57 FPS pendant capture ; run `R4L_START_GAME=1` : stage `UGCGame`, `join: initialized dm` puis échec réseau | OK |

### 10.2 Erreurs rencontrées et résolutions

| # | Erreur / symptôme | Cause racine | Résolution |
|---|---|---|---|
| 1 | `Error: Unable to load rbxasset://configs/UniversalAppPatchConfig/UniversalAppPatchConfig.json` puis `Error loading core scripts: No verified patch could be loaded` | `assetFolderPath` valait `/tmp/r4l/assets` (un niveau trop haut) et aucun cache `OTAPatchBackups` n'existait dans `appData/` | `assetFolderPath = /tmp/r4l/assets/assets/content/` + copie de `OTAPatchBackups` dans `appData/` |
| 2 | `returnToLuaAppInternal: ... App not yet initialized` et aucun rendu malgré des appels de surface valides | La couche Java n'appelait jamais `nativeAppBridgeStartLuaAppDM()` (repéré dans le DEX, méthode `NativeGLInterface.nativeAppBridgeStartLuaAppDM:()V`) ; sans cela la LuaApp ne charge ni patch ni DataModel | Appel ajouté dans `activity_child` juste après `StartAppWithParams` |
| 3 | `Mode 4 failed: "Error creating context: could not find suitable config (ffffffff)"` | `eglGetDisplay`/`eglInitialize`/`eglChooseConfig`/`eglGetError` étaient des stubs génériques retournant `-1` | Pont EGL/GLESv2 vers Mesa hôte dans `shim/egl_gles_shim.c` |
| 4 | `Mode 6 failed: "Android version is too old to activate Vulkan"` (avertissement persistant) | Le moteur refuse Vulkan sur la version d'API simulée ; sans incidence | GLESv2 (Mode 4) utilisé à la place ; piste ultérieure : API level / `AConfiguration` pour activer Vulkan (M5+) |

### 10.3 Limites restantes constatées (non bloquantes pour M4)

- **Réseau/HTTP du moteur** : `HttpError: DnsResolve` sur `users.roblox.com`, `assetdelivery.roblox.com`, `apis.roblox.com`… alors que l'hôte fonctionne (`curl https://users.roblox.com/` → TLS/HTTP 200). `strace -f -e trace=network` montre que les requêtes DNS du moteur (UDP 53 vers la passerelle locale) reçoivent bien des réponses, mais aucun `connect()` vers le port 443 n'est émis (seul un `connect()` vers une adresse IP locale:5052 apparaît) → à creuser en M6 (résolveur/proxy/connectivité JNI).
- **Lancement d'expérience** : avec `R4L_START_GAME=1`, `StartGameParams` factice (place 1818, userId 1) mène au stage `UGCGame` et à `UgcExperienceController: join: initialized dm` ; le join échoue faute de réseau et `SurfaceController::RenderJob::stepDataModelJob: No DM yet` laisse la fenêtre noire. En mode par défaut (LuaApp), le menu s'affiche (images distantes manquantes à cause du réseau).
- **Audio** : `FMOD API error, FMOD_RESULT:51` / `FMOD initialization failed` (OpenSL ES/AAudio non implémentés) → M5.
- **Avertissements** : `ScreenProtocolCore: Couldn't parse edge insets` (champ JNI manquant, sans impact visuel).
- **Stubs restants** : 32 uniques (`AMedia` 23, `AImage` 7, libc:misc 2) — aucun n'est appelé par le chemin de rendu actuel.

### 10.4 Métriques M4 (mesurées)

| Métrique | Valeur |
|---|---|
| `cargo test --workspace` | **2/2** OK |
| `r4l selftest` | OK |
| `scripts/preflight.sh` | 0 échec (`docs/preflight-output.txt`) |
| Résolutions `libroblox.so` | **198 shim**, **408 hôte**, **33 → stub (32 uniques)** — GLES 0, EGL 0, NDK 30, libc:misc 2 |
| Rendu | GLESv2 via Mesa/X11 (EGL 1.5, `EGL_SUCCESS`) ; fenêtre 1280×720 « Roblox4Linux » |
| Cadence | **60,3–61,6 FPS** (vsync), 420+ frames en 7 s |
| Première image | UI Roblox rendue (2245 couleurs uniques, fond `(22,22,22)`) vers t≈2 s |
| Stages FLog | `Native` → `InitializedLuaApp` → `LuaApp` → `InitializedLuaApp` → `UGCGame` |

### 10.5 Reproduire M4

```bash
cd Roblox4Linux
cargo build --release
# prérequis locaux : /tmp/r4l/assets/assets (extrait de base.apk) et appData/OTAPatchBackups
# menu LuaApp par defaut (s'arrete a InitializedLuaApp/LuaApp)
R4L_GFX_DEBUG=1 R4L_HOLD=8 ./target/release/r4l run /tmp/r4l/libroblox.so
# tentative de lancement d'experience (UGCGame)
R4L_START_GAME=1 R4L_PLACE_ID=1818 R4L_HOLD=8 ./target/release/r4l run /tmp/r4l/libroblox.so
```

`R4L_GFX_DEBUG=1` journalise l'initialisation EGL/GLES et la cadence (`[r4l:gfx] eglSwapBuffers frame=… fps=…`).

---

## 11. Jalon M6/M5 — entrée en jeu complète et lancement direct (2026-12-22)

### 11.1 Travaux réalisés

- **Auth + handshake + challenge** : validés avec un cookie jar de compte de test ; `0x9B` résolu comme le solveur de référence ; `0x90` accepté par le serveur.
- **Sélection RbxTransport** : `FFlagRefactorIngressFlow=True`, `FFlagUseRbxTransportClient=True`, `FFlagSendsGoThroughConnection=True` (`selectedTransport=RbxTransport`).
- **Flags** : le payload complet Sober (27 929 flags) avec `DFIntAndroidDeprecationPhase=0` est **embarqué par défaut** dans le binaire (`config/flags_full_phase0.json`, `include_str!` dans `crates/r4l-core/src/jni.rs`). Surcharge possible via `R4L_CLIENT_SETTINGS_FILE`.
- **Écran de mise à jour Android** : causé par `DFIntAndroidDeprecationPhase=3` + `DFStringAndroidDeprecationMinUpgrade=26` ; `DFIntAndroidDeprecationPhase=0` restaure Home.
- **Réplication** : avec le payload complet, `Joining game` → `Connection accepted` → `serverId` réel → `Assigned peer id` → `Join snapshot timer` → `onGameLoaded: placeId:<id>` ; aucune erreur de réplication. Avec `flags_min.json` (netflags10 + phase 0), échec `Top replication container definition included invalid class network id` / `Too many top replication containers`, puis `Lost connection` (le processus ne crashe pas : c'est une déconnexion de réplication).
- **Rendu 3D confirmé** : captures analysées via PIL/OCR après `onGameLoaded` : HUD de jeu visible (« Appuie sur Échap pour libérer la souris », inventaire d'armes, joueur du compte de test) ; les warnings `shader … is not available` sont des fallbacks sans blocage visuel.
- **Lancement direct déterministe** : `R4L_START_GAME=1 R4L_PLACE_ID=<id>` fonctionne désormais. Cause du blocage précédent : `StartGameParams.joinRequestType` était simulé à `-1` ; la valeur **`0`** déclenche `UgcExperienceController: submitStartGameTask` → `NetworkClient:Create` → `Joining game`. `gameId` vide est accepté, `surface`/`platformParams`/`userId` réels sont utilisés.
- **Entrée UI** : clic fonctionnel (Home → ExperienceDetail → bouton bleu) ; cartes Home rotatives ; saisie texte toujours non branchée.

### 11.2 Commandes de validation

```bash
cd Roblox4Linux
cargo build --release
# lancement direct, sans variable de flags (payload complet embarque)
R4L_HOLD=20 R4L_LOG_BASE=1 R4L_JNI_NOFORK=1 \
R4L_START_GAME=1 R4L_PLACE_ID=1818 \
./target/release/r4l run /tmp/r4l/libroblox.so
# surcharge explicite des flags (debug / comparaison)
R4L_CLIENT_SETTINGS_FILE=/tmp/r4l/flags_full_phase0.json R4L_HOLD=20 \
R4L_START_GAME=1 R4L_PLACE_ID=142823291 \
./target/release/r4l run /tmp/r4l/libroblox.so
```

### 11.3 Résultats mesurés (2026-12-22)

- `R4L_START_GAME=1 R4L_PLACE_ID=1818` sans `R4L_CLIENT_SETTINGS_FILE` : `Joining game … place 1818` à t≈8,10 s, `Connection accepted` à 8,48 s, `onGameLoaded: placeId:1818` à 10,19 s, aucune erreur de réplication.
- `R4L_START_GAME=1 R4L_PLACE_ID=142823291 R4L_JOIN_REQUEST_TYPE=0` : `Joining game … place 142823291` à 4,54 s, `onGameLoaded: placeId:142823291` à 6,26 s.
- Run clic avec payload complet sur place `124363529152986` : `onGameLoaded` à 9,02 s, HUD 3D confirmé par OCR.

### 11.4 Saisie texte X11 → moteur (2026-12-22)

- **Chaîne Android identifiée dans le dex** : `NativeGLJavaInterface.showKeyboard(id, manuel, [B texte initial, NativeTextBoxInfo)` puis, à chaque modification, le `TextWatcher` Java appelle `syncTextboxTextAndCursorPosition2(String, int)` ; la validation (Entrée) appelle `nativeReturnPressedFromOnScreenKeyboard(id)`, `nativePassText(id, texte, true, position)` puis `nativeReleaseFocus(id)`.
- **Piège `nativePassText`** : le 4e argument (`jboolean`) est un garde ; à `false` la fonction ne fait rien, à `true` elle applique le texte comme un commit (le moteur rend le focus et appelle `hideKeyboard`). `syncTextboxTextAndCursorPosition2` est donc le vrai chemin de frappe en direct.
- **JNI simulé complété** : `String.getBytes("UTF-8")` renvoie désormais le tableau d'octets réel (auparavant vide, donc texte vide côté natif).
- **Shim X11** : `XLookupString` alimente une file de texte (caractères imprimables, Latin-1) ; `r4l_input_take_text` l'expose au runtime. Les touches spéciales (Retour arrière, Entrée, Échap) sont traitées par le runtime Rust quand un `TextBox` est actif ; les autres touches restent transmises via `nativePassKeyEvent`.
- **Correctif sécurité** : `XLookupString` recevait par erreur `Display*` au lieu de l'événement X11, ce qui provoquait un SIGSEGV à la première touche ; corrigé (pointeur vers `XEvent`).
- **Résultat validé** : clic sur la barre de recherche (légèrement au-dessus du centre, y≈24 px relatifs), frappe de `Adopt Me` : `syncTextboxTextAndCursorPosition2("A"… "Adopt Me")` est appelé à chaque caractère, l'UI réagit et la recherche se lance à Entrée. Debug optionnel : `R4L_TEXT_DEBUG=1` journalise le texte transmis.
- **Lanceur fiable** : `scripts/play.sh [place_id] [secondes]` (ou `--home [secondes]`) nettoie `cache`/`external`, restaure `/tmp/r4l/files.hydrated` si besoin, supprime les logs, fixe `DISPLAY`, `R4L_HOLD`, `R4L_LOG_BASE`, `R4L_JNI_NOFORK` et lance directement la place demandée (défaut `1818`).
- **Sortie propre** : à l'expiration de `R4L_HOLD`, le runtime appelle `_exit(0)` après vidage des logs au lieu de démonter `libroblox.so` (les destructeurs statiques coupaient les requêtes HTTP en cours et provoquaient un SIGSEGV). Vérifié : `scripts/play.sh 1818 12` se termine avec code 0 après `onGameLoaded: placeId:1818`.

### 11.5 Reste à faire (M6/M7)

- Réduire les 27 929 flags au strict nécessaire réseau/réplication et rendre le ddmin fiable à place fixe.
- Confirmer l'audio ALSA/FMOD en jeu ; évaluer les shaders manquants et le mode Vulkan (optionnel).
- Hydratation `PlayerHydrationService` en run propre (timing avant `0x90`).
- Auth complète sans cookie jar Sober (login/WebView), packaging Flatpak (M7, non demandé), benchmarks (non demandés), nettoyage des hooks debug.

### 11.6 Correctifs d'entrée (clavier, texte, souris)

- **Bug « UTF8 » dans la barre de recherche** : `dispatch_call` ne recevait jamais l'objet cible (`this`) des appels d'instance ; `String.getBytes("UTF-8")` prenait donc l'argument charset comme handle de chaîne et renvoyait les octets de `"UTF-8"`. Correctif : les macros `call_fn!` transmettent désormais `target` à `dispatch_call`, et le handler `getBytes` utilise ce `target` comme handle de chaîne. Test validé : la recherche affiche bien `Adopt Me` et lance les résultats.
- **Touches de déplacement bloquées (zqsd)** : `r4l_input_poll` mettait les `KeyRelease` X11 en attente jusqu'à l'événement suivant, donc un appui-relâchement isolé laissait la touche enfoncée indéfiniment. Correctif : émission immédiate des relâchements, absorption des auto-répétitions X11 (`KeyRelease` + `KeyPress` de même timestamp/keycode via `XPeekEvent`), suivi `pressed_keys[]` pour ignorer les répétitions et les relâchements sans appui. Journal de test : chaque `(1,17,46,0)` (Z) est suivi de son `(0,17,46,0)`.
- **Touches numériques 1–5** : l'ancien mapping passait par le keysym X11, ce qui échoue en AZERTY (la rangée de chiffres est accentuée/ponctuée) et pouvait donner un keycode Android nul, donc aucun événement émis. Correctif : conversion directe du keycode X11 physique (`X keycode - 8` = code evdev) vers `KeyEvent.KEYCODE_*` ; le scan code transmis à `nativePassKeyEvent` reste `detail - 8`. Vérifié dans les logs : les touches 1/2/3 émettent `(down, scanCode=2/3/4, keyCode=8/9/10)` et leur relâchement.
- **Curseur X11 en double** : le shim crée un curseur pixmap 1×1 vide et l'applique à la fenêtre via `XDefineCursor` (le curseur Roblox est dessiné par le moteur). À valider visuellement.
- **Capture souris / modes** : instrumentation ajoutée (`R4L_INPUT_DEBUG=1` journalise les événements `[r4l:in] input …`, le mode souris du moteur et `nativeGetMainWindowIsMouseLockedCenter`). Analyse binaire : `nativeGetMainWindowIsMouseLockedCenter` lit le champ `+0x88` de l'input state du moteur et retourne vrai si sa valeur vaut 1 (`MOUSE_MODE_LOCK_CENTER`). `nativePassMouseMove` passe par le chemin `mode=1` (absolu + deltas), alors que `SendMouseDelta` (caméra verrouillée) passe par `mode=0` et exige `inputState+0x88 != 0` (sinon log `VirtualInput::SendMouseDelta: cursor is not locked.`). Le shim capture/centre le pointeur (`XGrabPointer` + `XWarpPointer`) quand le mode verrouillé est actif et envoie des deltas relatifs.
- **Debug** : `R4L_LOG_LIMIT=<n>` règle le plafond de lignes `[r4l:jni]` (défaut 1200) ; les lignes d'entrée `[r4l:in]` ne sont pas comptées dans ce plafond.

### 11.7 Indépendance vis-à-vis de Sober et capture souris

- **Suppression des chemins Sober codés en dur** : `jni.rs` utilise `R4L_DATA_DIR` (défaut `/tmp/r4l/files`), `R4L_OBB_DIR` (défaut `/tmp/r4l/obb`) et `R4L_COOKIE_FILE` (défaut `/tmp/r4l/cookies`, optionnel). `r4l report` cherche les APK dans `R4L_APK_DIR`, `./apk` ou `~/.local/share/roblox4linux/apk` ; `scripts/preflight.sh`, `scripts/gen_host_table.py` et `scripts/bench.sh` ne référencent plus Sober. Aucun binaire, chemin ou service Sober n'est requis à l'exécution ; les cookies utilisateur sont un simple import optionnel en attendant le flux de login natif.
- **Test souris en jeu (place 1818)** : instrumentation du mode moteur (`inputState+0x88`) — `MOUSE_MODE_FREE = 0`, `MOUSE_MODE_LOCK_CENTER = 1`, `MOUSE_MODE_LOCK_IN_PLACE = 2`.
  - Clic droit maintenu en 3e personne : le moteur passe en mode **2** (`LOCK_IN_PLACE`), la caméra tourne (différence d'image centrale 40,6 / 61,6 % de pixels changés).
  - Molette vers le haut jusqu'en 1re personne : le moteur passe en mode **1** (`LOCK_CENTER`) et `nativeGetMainWindowIsMouseLockedCenter` retourne vrai ; déplacement souris → rotation caméra (diff 101,2 / 99,1 %).
  - Le shim capture donc désormais le pointeur pour **mode != 0** (`XGrabPointer` + recentrage `XWarpPointer` + deltas relatifs) et masque le curseur X11 uniquement pendant la capture (`XDefineCursor` curseur vide, `XUndefineCursor` au retour en mode libre) pour éviter le double curseur sans priver les menus de curseur.
- **Touches 1–5 / outils** : équipement des outils fonctionnel après le mapping par scan code physique.

### 11.8 Validation finale souris / caméra et test de non-régression texte

- **Correctif de capture** : `XGrabPointer` était appelé avec `pointer_mode = GrabModeSync (0)`, ce qui gelait tous les événements souris dès la capture (plus de mouvements ni de relâchement). Passage en `GrabModeAsync (1)` + `XFlush` après le recentrage. Sans ce correctif, le clic droit passait en mode 2 mais aucun delta n'arrivait.
- **Test souris complet (place 1818, `R4L_INPUT_DEBUG=1`)** :
  - clic droit maintenu 3e personne (300 px horizontaux) : mode 2 (`LOCK_IN_PLACE`), deltas relatifs émis `(640,360,25,0)`, différence d'image centrale **57,7 %** de pixels changés → rotation caméra confirmée ;
  - souris libre (sans clic) : mode 0, aucun mouvement de caméra (différence ≈ bruit de fond 0 % au repos) ;
  - molette jusqu'en 1re personne : passage en mode 1 (`LOCK_CENTER`), `nativeGetMainWindowIsMouseLockedCenter = true` → capture du pointeur + curseur X11 masqué ;
  - déplacement 400 px horizontaux en 1re personne : **72,3 %** ; 200 px verticaux : **54,2 %** → regard 1re personne confirmé ;
  - Z maintenu 1 s en 1re personne : **16,7 %** de changement → déplacement du personnage confirmé ;
  - relâchement du clic droit : retour en mode 0, pointeur libéré et curseur X11 restauré.
- **Non-régression saisie texte** : relance de `test_text2.py` après les changements souris → OCR « Q Adopt Me » dans la barre de recherche, `syncTextboxTextAndCursorPosition2("Adopt Me", cursor=8)` reçu, résultats de recherche affichés.

### 11.9 Connexion Roblox indépendante de Sober (`scripts/login.sh`)

- Ajout de `tools/r4l-login.c` (C, WebKitGTK 4.1 / GTK 3) et `scripts/login.sh` : ouvre une fenêtre « Roblox4Linux - Connexion Roblox » sur `https://www.roblox.com/login`, laisse l'utilisateur se connecter dans la page officielle, puis lit les cookies de session via `WebKitCookieManager` et les écrit au format attendu (`nom=valeur; …`, chmod 600) dans `R4L_COOKIE_FILE` (défaut `/tmp/r4l/cookies`). Si la fenêtre est fermée avant connexion, aucun cookie n'est écrit (code retour 1).
- Dépendances installées : `libwebkit2gtk-4.1-dev`, `libgtk-3-dev` (apt). Compilation automatique au premier lancement de `scripts/login.sh`.
- Test de fumée : la fenêtre s'ouvre (960×720) et rend bien la page de connexion officielle (OCR : « Connexion à Roblox », « Identifiant/E-mail/Téléphone », « Mot de passe »). Aucun chemin/binaire/service Sober n'intervient dans le runtime, le lanceur ou l'outil de connexion.
- `cargo test --workspace`, `r4l selftest` et `scripts/preflight.sh` (avec `R4L_APK_DIR` pointant sur les APK locaux) : OK.

### 11.10 Alias `--menu` du lanceur

- `scripts/play.sh` ne reconnaissait que `--home` : `--menu` tombait dans la branche « place_id » et lançait une expérience. Ajout des alias `--menu`, `--home-menu`, `-m`, `home`, `menu` pour le mode menu, validation numérique du `place_id`, message d'erreur pour option inconnue. Ajout d'un raccourci racine `./play.sh` qui délègue à `scripts/play.sh`.

### 11.11 Plein écran, F11 et redimensionnement de la fenêtre

- **Plein écran au démarrage** : `egl_gles_shim.c` demande `_NET_WM_STATE_FULLSCREEN` par propriété EWMH avant le map puis via `XSendEvent` (XFWM4 applique le plein écran, ici 1366×768). `R4L_FULLSCREEN=0` permet de démarrer en fenêtré.
- **Bascule F11** : dans `r4l_input_poll`, la touche F11 (keycode X11 95 / evdev 87) est avalée et envoie le message EWMH `_NET_WM_STATE_FULLSCREEN` ADD/REMOVE. Vérifié : 1366×768 → F11 → fenêtre 1280×720 → F11 → 1366×768.
- **Redimensionnement du rendu** : la taille réelle de la fenêtre X11 est relue via `XGetGeometry` (`r4l_gfx_get_size`, exposée aussi à `ANativeWindow_getWidth/Height`). Dans la pompe Rust, chaque changement de dimensions est journalisé (`[r4l:in] window resize -> LxH`) et notifié au moteur par `onSurfaceChangedNative` + `onSurfaceRedrawNeededNative`, comme le ferait Android. Les coordonnées d'entrée sont normalisées sur la taille courante.
- **Validation initiale** : captures analysées (PIL) en plein écran, fenêtre 900×600 et 1000×500 : contenu 3D sur toute la surface, aucune bande noire (≈0 % de pixels noirs sur les bords), log des resize 1366×768 → 1280×720 → 900×600 → 1000×500 → 1366×768.
- **Limite constatée ensuite** : l'enveloppe X11 et la surface EGL changeaient bien de taille, mais le moteur continuait d'appeler `glViewport(0,0,1366,768)` : la scène 1280×720/16:9 était donc recadrée (crop) au lieu d'être réellement remise en page. Voir §11.12 pour le correctif.


### 11.12 Correctif du vrai redimensionnement (fin du crop)

- **Symptôme** : après redimensionnement de la fenêtre (F11 ou `xdotool windowsize`), la surface EGL et `ANativeWindow_getWidth/Height` prenaient bien la nouvelle taille (ex. 900×600), mais le rendu restait en `glViewport(0,0,1366,768)` : le contenu était simplement recadré.
- **Diagnostic** :
  - Ajout de logs de débogage (`R4L_GFX_DEBUG=1`) autour de `glViewport`, `eglQuerySurface` et `ANativeWindow_getWidth/Height` dans `crates/r4l-core/shim/egl_gles_shim.c` et `bionic_shim.c`.
  - Désassemblage de `libroblox.so` : `onSurfaceChangedNative` met à jour `savedWidth/savedHeight`, puis appelle le callback `onNativeWindowResized` → écrit `APP_CMD_WINDOW_RESIZED` (cmd 3) dans le pipe de l'app. Le handler de l'app (`0x298a040`) ignore le cmd 3 (simple log `APP_CMD_WINDOW_RESIZED`), donc le renderer n'est jamais resynchronisé par cette voie.
  - Côté Java (dex `classes2.dex`), `uh.j0.updateSurface()` rappelle `NativeGLInterface.nativeAppBridgeV2UpdateSurfaceGameWithPlatformParams(surface, PlatformParams, activity)` quand le graphisme est déjà démarré. En natif, cet appel transmet la `ANativeWindow` au gestionnaire EGL (`0x31991d2`), pose un drapeau, et la boucle de rendu recrée la surface EGL (`0x3199206`) puis relit `eglQuerySurface(WIDTH/HEIGHT)` dans ses champs de taille.
- **Correctif** : dans la pompe Rust (`crates/r4l-core/src/jni.rs`), lors d'un changement de dimensions détecté par `r4l_gfx_get_size`, on appelle désormais `nativeAppBridgeV2UpdateSurfaceGameWithPlatformParams(surface, pp, activity)` **avant** `onSurfaceChangedNative` + `onSurfaceRedrawNeededNative` (comme le ferait `updateSurface()` côté Java).
- **Validation** :
  - Logs `R4L_GFX_DEBUG=1` : `window resize -> 900x600` → `EGL surface size = 900x600` → `glViewport(0,0,900,600)` ; `window resize -> 1000x500` → `EGL surface size = 1000x500` → `glViewport(0,0,1000,500)` ; le viewport suit donc la fenêtre.
  - `test_window.py` : plein écran 1366×768 → F11 1280×720 → 900×600 → 1000×500 → F11 1366×768, logs de resize présents, contenu rempli sur toute la surface, bandes noires ≈0 % (la bande basse à 100 % de `w1` vient uniquement de la capture X11 bornée à l'écran 1366×768, fenêtre à y=62).
  - Non-régression : `test_text2.py` (R4L_FULLSCREEN=0) → OCR des suggestions « adopt me » ; `test_mouse2.py` → 3e personne 55,3 % / 72,7 %, bruit fond 0,4 %, zoom 1re personne, déplacement 400 px 64,7 % / 77,9 %, vertical 200 px 53,6 % / 79,9 %, Z 1 s 45,1 % / 72,7 % ; `cargo test --workspace` OK, `r4l selftest` OK, `scripts/preflight.sh` OK.


### 11.13 Autonomie complète vis-à-vis de Sober (APK inclus)

- **Objectif** : ne plus dépendre d'aucun fichier Sober/Vinegar, y compris les APK.
- **Obtention des APK** : bundle officiel Roblox `2.745.1142` (versionCode `20136`) téléchargé depuis APKMirror (`roblox-2-745-1142-android-apk-download`, bundle `base.apk` + 4 splits, 210 139 075 octets, SHA-256 `65515a2deb4d32243d24bdab463c91ced1500d77d3538a59bc770526f97c4233`). Les APK requis ont été extraits du bundle dans `apk/` :
  - `apk/base.apk` — SHA-256 `fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a`, identique à l'APK utilisé jusqu'ici ;
  - `apk/split_config.x86_64.apk` — SHA-256 `51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb`, identique lui aussi.
  - Les deux APK sont signés par le certificat Roblox Corporation `2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a` (vérifié `apksigner`).
- **Nouveau script `scripts/prepare.sh`** : cherche les APK dans `R4L_APK_DIR`, `./apk` (ou accepte un bundle `.apkm`), `~/.local/share/roblox4linux/apk` ; vérifie la signature Roblox des deux APK (et les hashes épinglés à titre informatif), puis extrait `libroblox.so` du split x86_64 et `assets/*` de `base.apk` dans `${R4L_ROOT:-/tmp/r4l}`. Refuse tout APK dont la signature n'est pas celle de Roblox.
- **Lanceur** : `scripts/play.sh` appelle automatiquement `scripts/prepare.sh` si `libroblox.so` ou `assets/assets` manquent. `scripts/preflight.sh` cherche désormais les APK dans `./apk` par défaut et vérifie la signature des deux APK.
- **Nettoyage** : suppression des répertoires parasites `./appData/` et `./cache/` à la racine du projet (artefacts de tests antérieurs, dont des sauvegardes OTA issues de l'installation Sober) ; aucun code ne les lisait. Documentation : `apk/README.md` (provenance, hashes, signature, rappel CGU/non-redistribution), `README.md`, `docs/roadmap.md`, `docs/gap-report.txt` et `docs/preflight-output.txt` régénérés.
- **Validation** :
  - Extraction propre : `mv /tmp/r4l/libroblox.so /tmp/r4l/assets` puis `./scripts/prepare.sh` → `base.apk`/`split` signature Roblox OK, 112 Mo `libroblox.so` (identique bit à bit), 599 fichiers assets (identiques).
  - `./scripts/preflight.sh` → OK (APK dans `./apk`, signatures des deux APK OK).
  - Lancement réel `./scripts/play.sh 1818 20` : `Joining game ... place 1818`, `Connected to server`, `onGameLoaded: placeId:1818`, sortie code 0.
  - `strace -f -e trace=%file ./scripts/play.sh 1818 8` : **0** accès à un chemin contenant `sober`/`vinegar`, `onGameLoaded: placeId:1818` OK.
  - `grep -rniE 'sober|vinegar' scripts tools crates apk` : aucune dépendance (seulement deux commentaires/docs rappelant l'absence de Sober).
  - Limite légale rappelée : APKMirror est un miroir tiers des APK Roblox ; ne pas redistribuer les APK, respecter les CGU Roblox, aucun contournement d'anti-cheat.

### 11.14 P0.1 — Rejoin après Leave (rejeu du cycle `Activity.recreate()`)

- **Symptôme** : après un `Leave` depuis une expérience, la LuaApp restait navigable (Home, recherche, fiche expérience) mais le clic sur Play ne lançait plus rien : impossible de rejoindre un 2e jeu sans redémarrer `r4l`.
- **Cause racine** : le moteur seul ne remet pas le bridge dans l'état d'une activité recréée. L'ancienne séquence (`LeaveGame` → `StartLuaAppDM` → `UpdateSurfaceApp`) réaffichait l'interface mais laissait le bus d'événements de l'UI attaché à l'ancienne session. L'analyse du dex (`ExperienceSession`, `uh.j0`, `uh.f`, `NativeGLInterface`) montre que le retour à `MainGameActivity` passe par le cycle complet `DestroyApp` → `InitWithParams` → `StartAppWithParams` → `StartLuaAppDM` → `UpdateSurfaceApp`, et que le callback Java `gameDidLeave` appelle `nativeOnFragmentStop()`.
- **Correctif (`crates/r4l-core/src/jni.rs`)** :
  - dans `CallStaticVoidMethod` pour `NativeGLJavaInterface.gameDidLeave` : appel de `nativeOnFragmentStop()` puis programmation différée du redémarrage (`R4L_LEAVE_DELAY_MS`, défaut `900` ms) ;
  - dans la pompe : `nativeAppBridgeV2LeaveGame()` (désactivable par `R4L_LEAVE_NATIVE=0`) → `nativeAppBridgeV2DestroyApp()` → `nativeAppBridgeV2InitWithParams(InitParams)` → `nativeAppBridgeV2StartAppWithParams(StartAppParams)` → `nativeAppBridgeStartLuaAppDM()` → `nativeAppBridgeV2UpdateSurfaceAppWithPlatformParams(surface, pp)` (désactivable par `R4L_LEAVE_SURFACE=0`) ;
  - les variantes expérimentales `R4L_LEAVE_MODE` ont été retirées ; `R4L_LEAVE_FIX=0` permet encore de désactiver la reprise pour comparaison.
- **Validation finale** (`DISPLAY=:99 timeout 235 python3 /tmp/r4l/lr_multi.py`, état `/tmp/r4l/files.hydrated` restauré) :
  - `game1 loaded 1818` → Leave → `returnToLuaApp OK` → reinit OK → clic bouton bleu `(628,255)` → `onGameLoaded: placeId:89638514193211` (Adopt Me) ;
  - Leave → `returnToLuaApp OK` → reinit OK → clic bouton bleu `(628,243)` → `onGameLoaded: placeId:185655149` (MeepCity) ;
  - `RESULT cycle1 place 89638514193211`, `RESULT cycle2 place 185655149`, `DONE`.
  - Logs moteur : `returnToLuaApp: (stage:UGCGame)` → `setStage: (stage:InitializedLuaApp)` → `Joining game ... place 89638514193211` → `onGameLoaded` ; idem pour `185655149`. Aucun crash/fatal.
  - Note : le test `lr_multi.py` attend 10 s après le retour pour laisser l'UI se stabiliser ; le délai runtime réel est de 900 ms.

### 11.15 P0.2 — Mémoire : références JNI, mesure et soak long

- **Instrumentation** : `R4L_MEM_DEBUG=1` ajoute dans la pompe un relevé toutes les 15 s (`[r4l:mem] t=…s rss=…Mo handles=… strings=… classes=… methods=… fields=… objs=… arrays=… dbuf=… refs=… delL=… delG=… popF=… newG=…`), lu depuis `/proc/self/statm`.
- **Audit du shim JNI (`crates/r4l-core/src/jni.rs`)** : `DeleteLocalRef`/`DeleteGlobalRef` étaient des no-ops, `PushLocalFrame`/`PopLocalFrame` aussi, et `FindClass`/`GetObjectClass`/`GetMethodID`/`GetFieldID`/`NewStringUTF`/`NewObject`/`NewByteArray`/`NewDirectByteBuffer` créaient des handles et des entrées de maps sans borne.
- **Correctif** :
  - handles « pinned » créés par `r4l` et passés au moteur (`make_object`, `new_pinned_string`) : jamais libérés par les `Delete*Ref` du moteur ;
  - handles locaux gérés (`new_local_object`, `new_string_handle`) : enregistrés dans `REF_COUNTS` et dans la pile de frames locales du thread (`LOCAL_FRAMES`) ;
  - `NewGlobalRef`/`NewLocalRef` incrémentent le compteur ; `DeleteLocalRef`/`DeleteGlobalRef` le décrémentent et suppriment `STRINGS`/`OBJECT_CLASSES`/`ARRAYS`/`DIRECT_BUFFERS` quand la dernière référence disparaît ;
  - `PushLocalFrame`/`PopLocalFrame` libèrent les locaux de la frame et promeuvent le handle de retour dans la frame parente ;
  - déduplication des handles de classes (`CLASS_HANDLES`), méthodes (`METHOD_IDS`) et champs (`FIELD_IDS`) ; `GetObjectClass` retourne un handle de classe interné.
- **Mesures après correctif** :
  - jeu direct 1818 (120 s) : RSS ~1138→~1160 Mo, compteurs JNI `4474/52/51/175/44/32/1/0` et `refs=64` constants ;
  - Adopt Me `89638514193211` (120 s) : chargement 1593→1677 Mo, compteurs JNI constants ;
  - `soak3` (place 3351674303, 240 s, `/tmp/r4l/soak3.sh`) : RSS 1888 Mo à 15 s → 2218 Mo à 30 s puis plateau 2190–2226 Mo ; compteurs JNI constants ;
  - `soak4` (même place, 900 s, `/tmp/r4l/soak4.sh`, `R4L_HOLD=900`) : RSS 2234 Mo à 120 s → 2241 (300 s) → 2251 (600 s) → 2289 Mo à 900 s (PSS 2304839 Ko, 55 threads, 50 fds, aucun crash). Compteurs JNI constants de 15 s à 900 s : `handles=4474 strings=52 classes=51 methods=175 fields=44 objs=32 arrays=1 dbuf=0 refs=64 delL=1 delG=32 popF=0 newG=38`.
  - Snapshots `smaps` 120/300/600/840 s : la totalité de la variation RSS résiduelle est dans les **deux réservations anonymes `rw-p` de 1 Go** du moteur (arène A 921→922→928→929 Mo, arène B 419→438→431→445 Mo) ; toutes les autres régions sont stables. Ces arènes sont gérées par l'allocateur natif du moteur, pas par le shim Rust/C.
  - Soak historique pré-correctif (19 min, même place) : RSS 1720→2385 Mo, PSS 1673→2338 Mo, 140 erreurs `AssetResolutionWorkflow` ; la croissance d'aujourd'hui est limitée à ~+55 Mo en 13 min (≈4 Mo/min) avec 22 erreurs d'assets, et les maps JNI ne croissent pas. La croissance résiduelle par vagues dans l'arène B correspond à la charge d'assets/scripts du jeu (allocateur/caches moteur), pas à une fuite identifiée du runtime `r4l`.
- **Vérifications** : `cargo test --workspace` OK (2 tests) ; `r4l selftest` OK ; 143 créations de threads observées sur un run de 4 min mais nombre de threads stabilisé à 55 et fds 47–53 (pas de fuite de threads/fds).

### 11.16 Correctif touches de mouvement bloquées (Z qui reste enfoncée)

- **Symptôme rapporté en jeu réel** : parfois une touche de mouvement (ex. Z) reste active et le personnage continue d'avancer jusqu'à un nouvel appui sur la même touche, sans être systématique.
- **Causes identifiées dans le shim d'entrée (`crates/r4l-core/shim/egl_gles_shim.c`) et le pont JNI (`crates/r4l-core/src/jni.rs`)** :
  - au passage en capture souris (`g_mouse_locked`), l'état `pressed_keys` était remis à zéro sans envoyer les KeyRelease au moteur : une touche maintenue pendant le verrouillage restait enfoncée côté moteur ;
  - pendant la saisie texte (`active_id != 0`), les KeyRelease étaient filtrés comme les KeyPress : une touche relâchée pendant l'ouverture du clavier restait bloquée ;
  - l'auto-repeat X11 (`KeyRelease` + `KeyPress` au même timestamp) pouvait laisser passer un Press si la Release était absorbée après remise à zéro de l'état (perte de focus, verrouillage souris) ;
  - une perte de focus fenêtre (Alt-Tab, clic ailleurs) privait le client du KeyRelease physique.
- **Correctif** :
  - les transitions de capture souris ne vident plus `pressed_keys` (l'état clavier est indépendant du pointeur) ;
  - tout KeyRelease est transmis au moteur, y compris pendant la saisie texte ;
  - suivi des Press d'auto-repeat par timestamp (`last_rel_t`/`last_rel_valid`) pour ne jamais les prendre pour un nouvel appui ;
  - fenêtre X11 abonnée à `FocusChange` : sur `FocusOut`, toutes les touches encore marquées enfoncées sont relâchées vers le moteur ;
  - filet de sécurité dans `r4l_input_poll` : toutes les ~240 ms, `XQueryKeymap` compare l'état physique réel du clavier et émet un KeyRelease pour toute touche que le shim croit enfoncée alors qu'elle est relâchée.
- **Validation sous Xvfb** (`DISPLAY=:99`, `R4L_INPUT_DEBUG=1`, `play.sh --menu`) : appui simple Z → `type=1 i=(1,44,54,0)` puis `(0,44,54,0)` ; appui maintenu + perte de focus (`XSetInputFocus` racine) → KeyRelease `(0,44,54,0)` immédiat, aucun Press parasite résiduel. `cargo build --release` OK, `cargo test --workspace` OK, `r4l selftest` OK.

### 11.17 Persistance de la session Roblox entre deux lancements

- **Symptôme** : fermer le jeu puis relancer `r4l` obligeait à se reconnecter.
- **Causes** : `r4l` ne transmettait le fichier de cookies au moteur qu'au démarrage (`nativeSetMultipleCookies`) et ne le réécrivait jamais ; or le moteur fait tourner/rafraîchit `.ROBLOSECURITY` pendant la session. De plus le fichier par défaut était dans `/tmp/r4l/cookies` (volatile) et `scripts/play.sh` vide `cache/` à chaque lancement.
- **Correctif** :
  - `crates/r4l-core/src/jni.rs` : le jar de cookies est exporté depuis le moteur via `nativeGetCookiesInNetscapeFormat(https://www.roblox.com)`, converti en `nom=valeur; ...`, puis écrit atomiquement (mode 600) vers `R4L_COOKIE_FILE` toutes les 30 s et à la fermeture propre de la fenêtre. Les logs JNI n'impriment plus le contenu des cookies exportés.
  - Chemin par défaut déplacé vers `$XDG_DATA_HOME/roblox4linux/cookies` (repli `~/.local/share/roblox4linux/cookies`), avec lecture de l'ancien `/tmp/r4l/cookies` en secours ; `scripts/login.sh` et `tools/r4l-login.c` utilisent le même chemin (et le stockage WebKit persistant est placé à côté).
  - La réimportation au lancement accepte le format `nom=valeur; ...` de `login.sh` comme le format Netscape du moteur. Validé par deux lancements successifs (hors Xvfb, `R4L_HOLD=5`) : cookie factice chargé, exporté, rechargé et réexporté à l'identique (`.ROBLOSECURITY=test123; foo=bar`).


### 11.18 Suppression de l'outil de connexion externe (`login.sh`)

- **Décision** : `scripts/login.sh` et `tools/r4l-login.c` (fenêtre WebKitGTK externe + export manuel des cookies) ne fonctionnaient pas de manière fiable et ne sont plus nécessaires puisque la connexion se fait directement dans l'interface Roblox.
- **Suppression** : `scripts/login.sh`, `tools/r4l-login.c`, `images/quick-sign-in.png` ; dépendances WebKitGTK/GTK retirées des prérequis et de la documentation.
- **Conservé** : la persistance automatique de session côté runtime (export/réinjection des cookies du moteur vers `R4L_COOKIE_FILE`, cf. §11.17) fonctionne avec la connexion directe dans le client.


### 11.19 Réduction des flags embarqués

- **Payload** : `config/flags_full_phase0.json` (27 929 flags, 1,7 Mo) remplacé par `config/flags_phase0.json` (875 flags, ~50 Ko) ; `include_str!` mis à jour dans `crates/r4l-core/src/jni.rs`.
- **Méthode** : réduction par delta-debugging sur un test réel de connexion à la place 1818 (`Joining game` -> `Connection accepted` -> `onGameLoaded: placeId:1818`), complétée par `FIntLuaAppLoginRollout=100` pour l'affichage du menu d'accueil. Les essais intermédiaires qui ne joignaient pas la place étaient écartés.
- **Validation** : 875 flags suffisent pour afficher le menu et rejoindre une expérience (`onGameLoaded` atteint) ; le surcoût mémoire/binaire des flags est ramené de ~1,7 Mo à ~50 Ko. Surcharge toujours possible via `R4L_CLIENT_SETTINGS_FILE`.


### 11.20 Collage presse-papiers (Ctrl+V) dans les champs texte

- **Problème** : impossible de coller du texte depuis le gestionnaire de mots de passe ou une autre application dans les champs Roblox (login, recherche, chat).
- **Correctif** : le shim X11 (`crates/r4l-core/shim/egl_gles_shim.c`) détecte Ctrl+V / Ctrl+Shift+V / Shift+Insert, consomme la touche et lit la sélection X11 `CLIPBOARD` (UTF-8, repli `STRING`) sur une connexion X11 dédiée pour ne pas perturber les événements du jeu. Le runtime Rust (`crates/r4l-core/src/jni.rs`) ajoute le texte au champ actif et appelle `syncTextboxTextAndCursorPosition2`.
- **Validation** : sous Xvfb, collage de `HelloPaste123` dans le champ Username/Email/Phone de l'écran de connexion Roblox : log `collage X11 (13 octets)` puis `syncTextboxTextAndCursorPosition2("HelloPaste123", cursor=13)`.


### 11.21 Retour au payload complet des flags

- La réduction à 875 flags (§11.19) provoquait des régressions (texte des champs invisible, comportement de jeu bugué) : elle est annulée.
- `config/flags_phase0.json` est supprimé et `config/flags_full_phase0.json` (27 929 flags, 1,7 Mo) est restauré tel quel ; `include_str!` pointe de nouveau dessus.

### 11.22 Affichage du texte saisi (overlay X11)

- **Problème** : le texte tapé/collé dans les champs Roblox (login, recherche, chat) était bien transmis au moteur mais invisible à l'écran : sur Android, le client s'appuie sur l'EditText Java superposé à la surface GL, absent du runtime.
- **Correctif** : le shim X11 (`crates/r4l-core/shim/egl_gles_shim.c`) crée un petit bandeau overlay noir en bas de la fenêtre (`r4l_text_overlay_update` / `r4l_text_overlay_hide`) et y dessine le texte du champ actif (Xft UTF-8 si disponible). `crates/r4l-core/src/jni.rs` met à jour l'overlay à chaque `showKeyboard` / `syncTextboxTextAndCursorPosition2` et le masque à la validation, Échap ou `hideKeyboard`.
- **Validation** : sous Xvfb, saisie de `abcXYZ123` dans le champ Username de l'écran de connexion : le bandeau affiche le texte complet.

### 11.23 Overlay de texte aligné sur le champ (NativeTextBoxInfo)

- **Amélioration** : le bandeau générique en bas de fenêtre est remplacé par un overlay positionné exactement sur le champ actif (x, y, width, height, taille de police et couleur lus depuis `NativeTextBoxInfo`, construit par le moteur via `NewObjectV`).
- **Détail** : `crates/r4l-core/src/jni.rs` décode les arguments `va_list` du constructeur `NativeTextBoxInfo` ; `crates/r4l-core/shim/egl_gles_shim.c` expose `r4l_text_overlay_set_rect` et dessine le texte (Xft UTF-8) dans le rectangle du champ, sans bandeau en bas.
- **Validation** : sous Xvfb, saisie dans le champ Username de l'écran de connexion : le texte apparaît à l'intérieur du champ (`justtryingt_smabcXYZ123`).
