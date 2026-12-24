# Roblox4Linux (`r4l`)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/brand/r4l-horizontal-on-dark-2048.png">
    <img src="images/brand/r4l-horizontal-2048.png" alt="Logo Roblox4Linux (r4l)" width="560">
  </picture>
</p>


**Runtime expérimental Linux x86_64 pour le client officiel Roblox Android x86_64** — sans Wine, sans émulateur Android, sans machine virtuelle et sans traduction ARM.

Le client Windows de Roblox ne fonctionne pas sous Wine (Hyperion/Byfron), mais Roblox publie un APK Android contenant un binaire ELF natif x86_64 (`libroblox.so`). Roblox4Linux réimplémente en Rust et en C le minimum du système Android dont ce binaire a besoin au-dessus du noyau Linux.

> **État du projet : prototype fonctionnel, pas un produit fini.** Vérifié sur une machine de test : chargement de l'APK (572 199 relocations), menu d'accueil Roblox, et join direct d'une expérience jusqu'à `onGameLoaded()`. Voir [État](#état) et [Limites connues](#limites-connues).

[English version](README.md)

## État

Vérifié localement (code + exécutions réelles, pas seulement de la documentation) :

- `cargo build --release`, `cargo test --workspace`, `r4l selftest` et `scripts/preflight.sh` passent.
- Signature des APK officiels contrôlée ; `libroblox.so` est mappé et reçoit 572 199 relocations avec 0 ignorée ; 206 imports résolus par le shim, 400 par l'hôte, 32 en stub.
- Le menu d'accueil Roblox s'affiche et devient interactif via EGL/GLESv2 sur Mesa/X11.
- Le lancement direct d'une expérience (`R4L_START_GAME=1 R4L_PLACE_ID=1818`) atteint `onGameLoaded()` et se termine proprement.
- Capture clavier/souris, saisie texte, audio ALSA et plein écran/redimensionnement sont implémentés (voir `docs/journal.md` pour le journal de développement).

Encore incomplet :

- Gros payload de flags embarqué (~27 929 flags, 1,7 Mo) pas encore réduit au strict minimum.
- 32 symboles NDK non implémentés : 23 `AMedia*` (MediaCodec/MediaFormat), 7 `AImage*`, 2 divers. Le décodage vidéo/image via les API média Android n'est pas disponible.
- Pas de tests d'intégration automatisés du jeu ou de l'interface ; seuls les tests unitaires de hash et le selftest du chargeur sont automatisés.
- Pas de packaging Flatpak ni de suite de benchmarks complète/automatisée.

## À corriger

Bugs connus et éléments manquants, par ordre approximatif d'impact utilisateur :

- [x] ~~**Session perdue à la fermeture** : il fallait se reconnecter à chaque lancement car les cookies rafraîchis par le moteur n'étaient jamais réécrits.~~ Corrigé : export périodique et à la fermeture vers `~/.local/share/roblox4linux/cookies` (voir journal §11.17).
- [x] ~~**Paramètres non sauvegardés** : les paramètres graphiques et la sensibilité de la souris sont réinitialisés à chaque lancement au lieu d'être conservés entre les sessions.~~ Le dossier `files/` du moteur est désormais persistant dans `~/.local/share/roblox4linux/files` et lié à `/tmp/r4l/files` : les réglages survivent au nettoyage de `/tmp` et aux redémarrages.
- [ ] **Fragilité du cache** : un `/tmp/r4l/cache` résiduel peut provoquer un SIGFPE ; `scripts/play.sh` contourne le problème en vidant le cache à chaque démarrage.
- [ ] **API média en stub** : le décodage `AMediaCodec*` / `AImage*` n'est pas implémenté (pas de lecture média Android).
- [ ] **Flags embarqués trop volumineux** : le payload complet des flags du client (~1,7 Mo) est embarqué et devrait être réduit (tentative de réduction à 875 flags annulée : régressions UI/jeu).
- [x] ~~**Dossiers résiduels** : le moteur crée des dossiers vides `ContentProvider_<id>` dans le répertoire de travail.~~ Plus observé : ils sont créés dans le dossier de cache (`cache/ContentProvider_<id>`), supprimé avec le cache à chaque lancement.
- [ ] **Tests automatisés limités** : pas encore de tests automatisés UI/jeu/rejoin.
- [ ] **Packaging et benchmarks** : le packaging Flatpak et la suite de benchmarks complète/automatisée ne sont pas faits (`scripts/bench.sh` et `scripts/bench_parse.py` existent).

## Fonctionnement

```
                 ┌──────────────────────────── Linux x86_64 ───────────────────────────┐
 APK Roblox ──▶  │  r4l (CLI)                                                           │
 (fourni par     │   ├─ vérification APK (SHA-256 + signature Roblox)                   │
  l'utilisateur) │   ├─ chargeur ELF64 (PT_LOAD, relocations APS2, constructeurs)       │
                 │   ├─ shim bionic/NDK (libc, libm, libdl, liblog, ALooper, AAsset…)  │
                 │   ├─ pont JNI (JavaVM/JNIEnv simulés)                                │
                 │   ├─ pont EGL/GLESv2 → fenêtre Mesa/X11 (entrée, plein écran, resize)│
                 │   ├─ audio OpenSL ES/AAudio → ALSA                                   │
                 │   └─ moteur Roblox (libroblox.so) exécuté dans le processus          │
                 └──────────────────────────────────────────────────────────────────────┘
```

Le moteur Roblox est chargé comme une bibliothèque partagée et piloté via des interfaces Android `Activity`, JNI et NDK simulées. La JVM n'est pas importée : `JNI_OnLoad` reçoit un `JavaVM*`/`JNIEnv*` minimal implémenté en Rust. Aucun binaire Roblox n'est modifié et aucun mécanisme anti-triche ou d'intégrité n'est contourné.

## Prérequis

- Linux **x86_64**, noyau ≥ 5.11, CPU avec SSE4.2 (AVX recommandé), affichage X11.
- Mesa avec EGL/GLESv2 (OpenGL ES) ; ALSA (`libasound2`).
- Outils de compilation : Rust/Cargo (édition 2021), `gcc`, `ar`.
- Utilitaires : `apksigner` (Android build-tools), `unzip`, `sha256sum`, `curl`, `python3`, `strings` (`binutils`), `bash`.
- Optionnel : `gamemoderun`, `mangohud`, `flatpak` pour benchmarks/performances.

Exemple sur Debian/Ubuntu :

```bash
sudo apt-get install -y build-essential cargo apksigner unzip \
  curl python3 binutils pkg-config libasound2 \
  mesa-utils libegl1 libgles2
```

## Installer les APK Roblox officiels

**Aucun APK n'est distribué dans ce dépôt.** Vous devez fournir ou télécharger vous-même les APK officiels Roblox Android x86_64.

### Installation automatique (sans compte)

```bash
./scripts/install.sh
```

Le script interroge une source publique sans compte (`rbxoffsets`) pour connaître la dernière version x86_64 disponible, la compare avec les APK déjà installés et **ne télécharge rien si la version installée est à jour ou plus récente**. Si une mise à jour est nécessaire, il télécharge l'APK universel, vérifie :

- le **SHA-256** par rapport aux métadonnées de la source ;
- la **signature Roblox Corporation** avec `apksigner` ;
- le package `com.roblox.client` et la version ;
- la présence de `lib/x86_64/libroblox.so`.

Il installe ensuite les APK dans `./apk/` (ou `~/.local/share/roblox4linux/apk/`) et force `scripts/prepare.sh` pour extraire `libroblox.so` et les assets. Il refuse toute version antérieure à `2.745.1142`.

Options utiles : `--source apkpure|rbxoffsets|auto`, `--dir <dossier>`, `--no-prepare`, `--check-only`. `--source auto` utilise `rbxoffsets` ; `apkpure` peut être forcé, mais son XAPK ne contient actuellement pas de split x86_64.

`scripts/play.sh` effectue cette vérification à chaque lancement : si les APK manquent ou qu'une version plus récente est disponible, il appelle automatiquement `scripts/install.sh` ; si tout est à jour il démarre directement. Hors ligne, il prévient et continue avec les APK existants.

### Installation manuelle

Version testée : Roblox **2.745.1142**, versionCode **20136** :

| Fichier | SHA-256 |
|---|---|
| `apk/base.apk` | `fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a` |
| `apk/split_config.x86_64.apk` | `51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb` |

Certificat de signature attendu (Roblox Corporation), SHA-256 :

`2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a`

- Depuis un appareil où Roblox est installé via Google Play, récupérer les APK splittés avec `adb` (`adb shell pm path com.roblox.client`, puis `adb pull`), en gardant `base.apk` et `split_config.x86_64.apk`.
- Ou télécharger un bundle officiel depuis un miroir (APKMirror, etc.) puis extraire `base.apk` et `split_config.x86_64.apk` du `.apkm` (archive ZIP ; `scripts/prepare.sh` peut aussi le décompresser automatiquement).

Placer les fichiers dans `./apk/`, ou indiquer le dossier via `R4L_APK_DIR`, ou les mettre dans `~/.local/share/roblox4linux/apk/`.

`scripts/prepare.sh` vérifie la signature Roblox des deux fichiers et refuse tout APK signé par un autre certificat. Ne redistribuez pas les APK ; respectez les conditions d'utilisation de Roblox.

## Compiler et lancer

```bash
cargo build --release
./target/release/r4l selftest     # selftest du chargeur
./scripts/preflight.sh            # contrôles hôte + outils + signature APK
./scripts/play.sh                 # ouvre le menu d'accueil Roblox jusqu'à fermeture de la fenêtre
./scripts/play.sh 1818            # lance une expérience (ici place 1818) jusqu'à fermeture de la fenêtre
./scripts/play.sh 1818 60         # lance la place 1818 pendant 60 s puis sort proprement
```

`scripts/play.sh` compile automatiquement `r4l` (`cargo build --release`) si le binaire manque, vérifie les APK au lancement (et appelle `scripts/install.sh` si besoin), puis appelle automatiquement `scripts/prepare.sh` si `libroblox.so` ou les assets manquent. Dossier de travail par défaut : `/tmp/r4l` (surcharge via `R4L_ROOT`). Le lanceur efface `cache/` et `external/` avant chaque lancement. Le dossier `files/` (réglages, stockage persistant) est conservé dans `~/.local/share/roblox4linux/files` et exposé via un lien vers `/tmp/r4l/files` : il survit au nettoyage de `/tmp` et aux redémarrages. `R4L_RESET=1` réinitialise aussi ce dossier persistant. Par défaut il n'y a pas de minuterie : le runtime se termine proprement quand vous fermez la fenêtre.

### Connexion

La connexion se fait **directement dans l'interface Roblox** au premier lancement de `scripts/play.sh` (écran de connexion du client). Aucun outil externe n'est nécessaire.

La session est conservée automatiquement : `r4l` exporte périodiquement les cookies rafraîchis par le moteur (dont `.ROBLOSECURITY`) vers `R4L_COOKIE_FILE` (défaut `~/.local/share/roblox4linux/cookies`, hors de `/tmp` pour survivre aux redémarrages) et les réinjecte au lancement suivant. Ne commitez et ne partagez jamais ce fichier.

![Bouton Quick Sign-In entouré sur la page de connexion Roblox](images/quick-sign-in.png)

Sur la page de connexion Roblox, cliquez sur le bouton **Quick Sign-In** entouré et suivez les instructions affichées sur votre autre appareil déjà connecté. Vous pouvez aussi cliquer sur l'image ci-dessus pour l'ouvrir en grand.

Lancement direct du runtime :

```bash
R4L_START_GAME=1 R4L_PLACE_ID=1818 R4L_HOLD=30 \
  ./target/release/r4l run /tmp/r4l/libroblox.so
```

## Commandes

| Commande | Rôle |
|---|---|
| `r4l verify <apk>...` | SHA-256, ABI, entrées `.so` et bloc de signature d'un APK |
| `r4l inspect <lib.so>` | Résumé ELF : `DT_NEEDED`, exports, imports, relocations |
| `r4l load <lib.so>` | Mappe la bibliothèque, applique les relocations, résout les symboles (sans exécuter) |
| `r4l symbols <lib.so>` | Liste la résolution `hôte/shim/stub` par symbole |
| `r4l jni <lib.so>` | Exécute les constructeurs ELF puis `JNI_OnLoad` dans un processus fils |
| `r4l run <lib.so>` | Exécute l'initialisation complète de GameActivity et la boucle du runtime |
| `r4l report [dir]` | Vérifie les APK et produit les statistiques de chargement/écarts |
| `r4l selftest` | Compile, charge et appelle un petit `.so` de test |

## Variables d'environnement utiles

| Variable | Défaut | Rôle |
|---|---|---|
| `R4L_ROOT` | `/tmp/r4l` | Dossier de travail temporaire du lanceur (`libroblox.so`, assets, cache) ; les cookies et `files/` persistants sont dans `~/.local/share/roblox4linux/` |
| `R4L_APK_DIR` | `./apk` ou `~/.local/share/roblox4linux/apk` | Où se trouvent les APK officiels |
| `R4L_COOKIE_FILE` | `~/.local/share/roblox4linux/cookies` | Cookies de session du moteur, exportés et réinjectés automatiquement par `r4l` |
| `R4L_HOLD` | non défini | Nombre de secondes optionnel avant sortie propre ; non défini, le runtime tourne jusqu'à fermeture de la fenêtre |
| `R4L_START_GAME` / `R4L_PLACE_ID` | non défini / `1818` | Rejoindre une expérience directement |
| `R4L_USER_ID` | `0` | Id utilisateur Roblox transmis à `StartGameParams` (à définir avec l'id de votre compte si nécessaire) |
| `R4L_FULLSCREEN` | activé | Mettre `0` pour démarrer en fenêtré (F11 bascule plein écran/fenêtré) |
| `R4L_DATA_DIR` / `R4L_OBB_DIR` | `/tmp/r4l/files` / `/tmp/r4l/obb` | Répertoires Android data/obb exposés au moteur |
| `R4L_ASSET_DIRS` | assets extraits | Surcharge du chemin de recherche des assets |

D'autres variables de débogage (`R4L_LOG_BASE`, `R4L_JNI_NOFORK`, `R4L_GFX_DEBUG`, `R4L_INPUT_DEBUG`, `R4L_TEXT_DEBUG`, `R4L_MEM_DEBUG`, `R4L_LEAVE_FIX`, …) sont documentées dans le code source.

## Arborescence

```
crates/r4l-core/      cœur Rust : parsing APK/ELF, chargeur, pont JNI, stubs, table hôte
  src/jni.rs          JavaVM/JNIEnv simulés, cycle de vie Android, pompe du runtime
  src/loader.rs       mappage ELF/relocations/résolution des symboles
  src/apk.rs          lecture ZIP/APK et contrôles d'intégrité
  shim/bionic_shim.c  shim bionic/NDK (ALooper, AAsset, ANativeWindow, libc…)
  shim/egl_gles_shim.c pont EGL/GLESv2 → Mesa/X11, entrée X11
  shim/audio_shim.c   OpenSL ES/AAudio → ALSA
crates/r4l-cli/       binaire en ligne de commande `r4l`
scripts/              prepare.sh, install.sh, play.sh, preflight.sh, scripts de benchmark
config/               flags du client Roblox embarqués
docs/                 ADR d'architecture, roadmap, journal de développement, rapports
images/brand/         logos r4l (PNG transparents) et images/web/ (favicons, icônes web)
apk/                  placer ici les APK officiels (ignoré par git)
```

## Limites connues et mises en garde

- **API média en stub** : `AMediaCodec*`/`AImage*` ne sont pas implémentés ; la lecture vidéo via les codecs média Android n'est pas disponible.
- **Fragilité du cache** : démarrer le moteur avec un `/tmp/r4l/cache` résiduel peut provoquer un SIGFPE ; `scripts/play.sh` vide le cache à chaque lancement. C'est un contournement, pas une correction de fond.
- **Répertoire courant** : le moteur Roblox peut créer des dossiers vides `ContentProvider_<id>` dans le répertoire courant (le lanceur fait `cd` dans le dépôt). Ils sont sans effet et ignorés par git.
- **Session** : la connexion se fait dans l'interface Roblox ; les cookies de session sont écrits dans `~/.local/share/roblox4linux/cookies` (mode 600 ; l'ancien chemin `/tmp/r4l/cookies` reste lu en secours). Ne pas commiter ni partager ce fichier.
- **Flags** : le payload complet des flags du client est embarqué dans le binaire (`config/flags_full_phase0.json`) ; surcharge possible via `R4L_CLIENT_SETTINGS_FILE`.
- **Tests** : la couverture automatisée se limite aux tests de hash et au selftest du chargeur ; les scénarios UI/rendu/entrée/rejoin sont validés manuellement pour l'instant.
- **Pas encore fait** : packaging Flatpak (M7), suite de benchmarks, décodage média, validation de stabilité longue à grande échelle.

## Cadre légal et avertissement

- Ce projet **n'est ni affilié à Roblox Corporation ni approuvé par Roblox Corporation**.
- Aucun APK ni binaire Roblox n'est distribué ici ; l'utilisateur doit obtenir lui-même les APK officiels. Ne les redistribuez pas.
- Le runtime ne modifie pas le binaire Roblox, ne contourne pas l'anti-triche ni les contrôles d'intégrité et ne redistribue aucun binaire tiers.
- Les conditions d'utilisation de Roblox s'appliquent ; utilisation à vos risques. Le projet est indépendant de Sober/VinegarHQ (aucun fichier, chemin ou service Sober n'est requis à l'exécution).
- Le code source est distribué sous **Apache License 2.0** — voir [LICENSE](LICENSE). Cette licence couvre uniquement le code original du projet, pas les binaires, assets, APK ou marques de Roblox.
