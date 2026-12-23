# ADR-0001 — Architecture cible de Roblox4Linux

- **Statut** : accepté
- **Date** : 2026-12-21
- **Contexte machine** : Debian 13 (trixie), noyau 6.12, x86_64 (SSE4.2, AVX2), GPU Intel (Mesa, Vulkan 1.4), X11.

## Décision

Exécuter le **client Roblox Android x86_64** dans un runtime de compatibilité Android écrit en Rust (espace utilisateur). Le rendu passe par **EGL/GLESv2 sur Mesa/X11** : c'était la cible initialement prévue en Vulkan natif, mais la traduction GLES→Vulkan n'a pas été nécessaire. Référence d'architecture : `Z3ki/sober-oss` (documentation d'ingénierie inverse de Sober).

## Faits établis

| Fait | Preuve |
|---|---|
| Le client Android x86_64 est un binaire natif | `split_config.x86_64.apk` → `lib/x86_64/libroblox.so`, 111,1 Mo, ELF64 x86_64 |
| 10 dépendances bionic | `DT_NEEDED` : libandroid, liblog, libOpenMAXAL, libmediandk, libGLESv2, libEGL, libOpenSLES, libdl, libm, libc |
| Point d'entrée connu | `JNI_OnLoad` exporté (595 exports, 587 imports, 554 relocations) |
| Signature officielle | `apksigner` : CN=Roblox Corporation / OU=GameEngine, cert SHA-256 `2bebd189…d12a`, v2/v3 présents |
| Le chargement est faisable | `r4l report` : mappage + 554/554 relocations appliquées, 384 symboles résolus sur l'hôte, 170 → stubs |
| Wine est une impasse | Hyperion (Byfron) bloque le client Windows ; documentation Vinegar/Sober 2024–2026 |
| ARM n'est pas une cible | Pas de split x86 pour ARM ; support ARM de Sober abandonné en sept. 2026 |

## Alternatives rejetées

1. **Wine/Proton + client Windows** — anti-cheat Hyperion, pas de support officiel, échecs non diagnosticables.
2. **Émulateur Android complet (Waydroid, etc.)** — surcoût mémoire/CPU, pas d'accès direct au GPU hôte, performance inférieure.
3. **Traduction ARM→x86 (type Box64/houdini)** — inutile ici puisque Roblox fournit x86_64.
4. **Réutiliser le runtime Sober** — fermé, non auditable, mais sert de **référence de performance** et de source d'APK pour les tests.

## Conséquences

- Surface à implémenter, chiffrée par `r4l report` : 72 fonctions GLES, 17 EGL, 55 NDK (AMedia 22, AConfiguration 9, ALooper 7, AAsset 6, AImage 6, ANativeWindow 5), ~26 divers (log, props, `AHardwareBuffer`, JNI `Java_com_roblox_*`).
- La JVM n'est pas importée : `JNI_OnLoad(vm, reserved)` reçoit un `JavaVM*` fourni par notre pont JNI minimal.
- Les symboles résolus sur l'hôte (384) le sont via `dlsym(RTLD_DEFAULT)` après chargement global de `libm.so.6`. Ils devront être **gelés** dans un tableau de compatibilité explicite (pas de résolution dynamique en production).
- Le runtime doit rester hors du périmètre anti-cheat : aucune altération du binaire, aucune falsification d'attestation.
