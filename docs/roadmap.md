# Roadmap runtime « from scratch » (horizons et critères de passage)

Chaque jalon a un **go/no-go** mesurable. Aucun jalon ne contourne l'intégrité du client.

| Jalon | Contenu | Critère de passage | Plan de secours |
|---|---|---|---|
| **M1 — Socle** ✅ | Vérif APK, parseur ELF64, chargeur + RELA, résolution hôte/stub, rapport d'écart | `r4l selftest` OK ; `r4l report` charge `libroblox.so` sans crash, 554 RELA appliquées | Stubs journalisés + arrêt propre |
| **M2 — Shim bionic** ✅ | Table hôte figée (400 symboles), shim C statique (logs/props/fortify/errno/stdio/`sysconf` bionic/data symbols), décodeur `DT_ANDROID_RELA` APS2, 2 485 constructeurs ELF, `JavaVM`/`JNIEnv` factices | `r4l jni` : 572 199 relocations, constructeurs exécutés, `JNI_OnLoad` retourne `0x00010006` sans signal (OK le 2026-12-21) | Stubs journalisés + arrêt propre |
| **M3 — JNI + démarrage** ✅ | `JNIEnv` étendu (`CallStatic*`, `Call*`, `NewObject`, chaînes, champs, `RegisterNatives`), classes Java simulées (locale, user, DeviceStaticParams), NDK de base (`ALooper`/`AAsset`/`AConfiguration`/`ANativeWindow`), shim pthread, un `JNIEnv` par thread, enchaînement `initializeNativeCode` → `onStartNative` → `onResumeNative` → `onSurfaceCreated/Changed/RedrawNeeded` | `r4l run` : `completed=true, signal=0`, tous les callbacks terminés (OK le 2026-12-21) ; **aucun appel EGL/GLES encore émis** | Instrumenter les callbacks Java `NativeHelper`/`NativeGLJavaInterface` pour déclencher la boucle de rendu |
| **M4 — Rendu** ✅ | Pont EGL/GLESv2 (91 symboles) → Mesa hôte (`libEGL.so.1`/`libGLESv2.so.2`) sur fenêtre X11 ; LuaApp Roblox démarrée (flags, AppBridgeV2, `StartLuaAppDM`, patch DataModel vérifié, assets `content/`+`ExtraContent`) | Fenêtre X11 « Roblox4Linux » avec UI Roblox rendue à **60+ FPS** (mesuré 60,3–61,6 FPS, 0 stub graphique) le 2026-12-21 | GLES→Vulkan via ANGLE/Zink si GLES direct insuffisant (non nécessaire) |
| **M5 — Boucle de jeu** ✅ | `ALooper`/`AAsset` (lecture depuis l'APK), entrée clavier/souris (scan codes physiques, relâchements immédiats, capture relative 1re personne et clic droit 3e personne, curseur X11 masqué en capture), audio ALSA/OpenSL ES, saisie texte X11 (`showKeyboard`/`syncTextboxTextAndCursorPosition2`/`nativePassText`), DataModel/join local | Menu Roblox affiché et interactif, recherche texte fonctionnelle, déplacement ZQSD, outils 1–5, caméra souris | Audio désactivé, entrée limitée |
| **M6 — Réseau & auth** 🟡 | Fenêtre de login WebKitGTK officielle (`scripts/login.sh` → `tools/r4l-login.c`, export des cookies vers `R4L_COOKIE_FILE`), cookies optionnels, lancement d'expérience, réplication, HUD 3D ; **autonomie complète** : APK officiels dans `./apk/` (APKMirror `2.745.1142`), extraction par `scripts/prepare.sh`, aucun fichier/chemin Sober | Connexion via `scripts/login.sh` + lancement d'une expérience ; `strace` sans aucun accès à un chemin Sober | Import de cookies utilisateur en attendant une intégration in-process du login |
| **M7 — Packaging** ⬜ | Flatpak `org.roblox4linux.Runtime`, .desktop, mises à jour avec hash épinglés | Installation propre sur machine vierge | Archive + script |

## Stabilisation P0 (2026-12-22) ✅

- **Rejoin après Leave** : rejeu du cycle `Activity.recreate()` (`LeaveGame` → `DestroyApp` → `InitWithParams` → `StartAppWithParams` → `StartLuaAppDM` → `UpdateSurfaceApp`) et `nativeOnFragmentStop()` sur `gameDidLeave`. Validé sous Xvfb sur 1818 → Adopt Me `89638514193211` → MeepCity `185655149` sans redémarrage (journal §11.14).
- **Mémoire** : références locales/globales JNI avec refcount, frames locales, libération des maps et déduplication classes/méthodes/champs. Compteurs JNI stables sur les runs menu/jeu et soak 15 min ; croissance résiduelle limitée aux arènes de l'allocateur natif du moteur (journal §11.15).
- **Entrée** : touches de mouvement bloquées corrigées (relâchement sur FocusOut, filet de sécurité `XQueryKeymap` toutes les ~240 ms, KeyRelease transmis pendant la saisie et en capture souris, auto-repeat suivi par timestamp) — validé sous Xvfb (journal §11.16).

## Travaux transverses

- **Gel des symboles** : sortir `dlsym(RTLD_DEFAULT)` du chemin de production (liste statique générée par `r4l report`).
- **Sécurité** : vérification SHA-256 + certificat avant tout chargement ; refus des APK non signés par Roblox.
- **Observabilité** : chaque stub appelé est journalisé une fois (nom, première pile d'appel).
- **Benchmarks** : `scripts/bench.sh` + `scripts/bench_parse.py` (r4l sous MangoHud, cf. `docs/journal.md`).
