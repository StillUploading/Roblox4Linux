# Official Roblox APKs (not included in this repository)

This folder is where **you** place the official **Roblox Player Android x86_64** APKs used by `r4l`. No APK is shipped in this repository, and `apk/*.apk` / `apk/*.apkm` are ignored by git.

Required files (tested version: Roblox `2.745.1142`, versionCode `20136`):

| File | SHA-256 |
|---|---|
| `base.apk` | `fff6fcb4b29a8d4ecf294e249ec4dd473a0dcabae01ceb4c063466145742498a` |
| `split_config.x86_64.apk` | `51b8f6da1c0844f8d73c7cd59fadadb2741e323f881da92d05d8c025a39da6fb` |

Expected signing certificate (Roblox Corporation), certificate SHA-256:

`2bebd189e8d3106401347056c93d045b61e20e22d0c3cbed85474aeb00a3d12a`

## How to get them

- **From Google Play / a device**: install Roblox on an Android device that supports x86_64 apps, then pull the installed APKs with `adb`:
  ```bash
  adb shell pm path com.roblox.client
  adb pull <path/to/base.apk> apk/base.apk
  adb pull <path/to/split_config.x86_64.apk> apk/split_config.x86_64.apk
  ```
- **From a mirror such as APKMirror**: download the Roblox `2.745.1142` bundle (or a newer release), then extract `base.apk` and `split_config.x86_64.apk` from the `.apkm` file (it is a ZIP archive). `scripts/prepare.sh` can also unpack a `.apkm` bundle placed in this folder.

Other lookup locations: `R4L_APK_DIR`, `./apk/`, or `~/.local/share/roblox4linux/apk/`.

## Verification and legal notes

`scripts/prepare.sh` checks the Roblox Corporation signature of both APKs with `apksigner` and refuses any APK signed by a different certificate. When the SHA-256 differs from the pinned values above, it only warns (Roblox has released a newer version) as long as the signature is still Roblox's.

APKs are property of Roblox Corporation. Do not redistribute them; obtain them from official channels and follow the Roblox Terms of Use. Roblox4Linux is not affiliated with or endorsed by Roblox Corporation.
