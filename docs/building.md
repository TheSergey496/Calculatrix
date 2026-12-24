# Building and releasing Calculatrix

This document describes the CI/CD pipeline, how to produce release builds, and how
to build Windows and Android locally **from Windows / PowerShell**. The pinned
toolchain is defined by `rust-toolchain.toml` (Rust 1.100.1) and must match the
Dioxus CLI (`dioxus-cli 0.7.10`, same version as the `dioxus` crate).

## 0. Current mode: temporary unsigned releases

**No persistent release keystore is configured yet.** The release pipeline runs in
a temporary mode:

- The Rust code is built in **release mode** (`--release`, fully optimized).
- Without a `[bundle.android]` signing config, `dx` 0.7.10 runs Gradle
  `assembleDebug`, so the APKs are **debug-signed** with the CI runner's
  throwaway debug key and are produced in `outputs/apk/debug/`. A truly unsigned
  APK cannot be installed on Android at all, so the debug-signed variant is used.
- Consequences while this mode is active:
  - Every release run generates a **different signing identity** → users must
    **uninstall the previous version** before installing a new one (no in-place
    updates).
  - The app is marked `debuggable` and is not minified (larger APK).
  - These APKs are fine for testing and early distribution, but are **not
    production-ready**.
- In `release.yml` the signing step is **commented out** and `APK_VARIANT` is set
  to `"debug"`. The release body carries a warning. See §4 for the re-enable
  checklist. Windows builds are unaffected (they never required signing).

## 1. CI overview

Two workflows live in `.github/workflows/`:

### `ci.yml` — normal CI (pushes to `main`/`master`, pull requests, manual dispatch)

| Job | Runner | What it does |
|---|---|---|
| `quality` | `ubuntu-latest` | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `scripts/check-boundaries.sh` |
| `build` | `windows-latest`, `macos-latest` | `cargo check --workspace --all-targets --locked` (compile check only, not a distributable) |
| `deny` | `ubuntu-latest` | `cargo deny check` (licenses / advisories / sources) |
| `android` | `ubuntu-latest` | Builds a **debug** `arm64-v8a` APK with `dx build`, verifies it (exists, non-empty, correct ABI, valid signature) and uploads it as an artifact |

### `release.yml` — releases (version tags `v*.*.*`, manual dispatch)

| Job | Runner | What it does |
|---|---|---|
| `android` | `ubuntu-latest` (matrix: `arm64-v8a`, `x86_64`, `armeabi-v7a`) | Builds a release-optimized APK per ABI (**currently debug-signed**, §0), verifies it, uploads `Calculatrix-android-<abi>.apk` |
| `windows` | `windows-latest` | Builds the release desktop app, packages `Calculatrix-windows-x86_64.zip` |
| `release` | `ubuntu-latest` | Waits for **all** builds, verifies every expected asset, checks the tag matches the workspace version, creates/updates the GitHub Release and attaches all files |

Permissions follow least privilege: both workflows default to `contents: read`;
only the `release` job gets `contents: write`. No credentials are stored in the
repository; when signing is enabled, Android signing material will come from
GitHub Secrets at build time.

If any required build fails, the `release` job does not run and nothing is
published. Missing or empty artifacts fail the job (`if-no-files-found: error`,
explicit asset checks) — a partial release cannot be published silently.

## 2. Release assets

| File | Contents |
|---|---|
| `Calculatrix-windows-x86_64.zip` | `calculatrix.exe`, `assets/`, `README.txt`, `LICENSE-MIT`, `LICENSE-APACHE` (portable; extract and run) |
| `Calculatrix-android-arm64-v8a.apk` | ARM64 phones/tablets (Rust target `aarch64-linux-android`) |
| `Calculatrix-android-x86_64.apk` | x86_64 emulators / Chromebooks (Rust target `x86_64-linux-android`) |
| `Calculatrix-android-armeabi-v7a.apk` | Older 32-bit ARM devices (Rust target `armv7-linux-androideabi`) |

Android baseline: `minSdk 24` (Android 7.0), `targetSdk`/`compileSdk 35`,
`build-tools 35.0.0`, `NDK 27.2.12479018`, JDK 17. These are set in
`apps/calculator-ui/Dioxus.toml` (`[android]`) and pinned in both workflows.

Each APK is verified in CI before upload: exactly one APK is produced, it is
non-empty, its `lib/<abi>/` entries match the matrix entry exactly (a wrong or
multi-ABI APK fails the job), and `apksigner verify` confirms a valid signature
(currently the temporary debug signature, §0).

## 3. Triggering a release

1. Bump `[workspace.package] version` in `Cargo.toml` (and refresh `Cargo.lock`
   with `cargo check`). The release job refuses to publish if the tag does not
   match the workspace version.
2. Commit, then tag and push:

   ```powershell
   git tag v0.1.0
   git push origin v0.1.0
   ```

3. `release.yml` builds everything and publishes a GitHub Release named after the
   tag with all four assets attached. Tags containing `-` (e.g. `v0.2.0-rc.1`)
   are marked as prereleases.

While unsigned mode is active (§0), tell your users to **uninstall the previous
version first** — every release is signed with a fresh throwaway key, so Android
will refuse an in-place update. The release body states this automatically.

**Dry run:** run `release.yml` manually via *Actions → Release → Run workflow* and
select a **branch**. All builds run and artifacts are uploaded, but nothing is
published (the `release` job only runs for `refs/tags/v*`). Select a **tag** ref
there to publish manually. Ordinary commits and PRs never create releases.

## 4. Android signing (prepared, currently DISABLED)

`dx` only runs Gradle `assembleRelease` when a `[bundle.android]` signing config
exists; otherwise it falls back to a **debug-signed** APK even with `--release`.
That fallback is what the pipeline currently uses (§0). Debug keys on CI runners
are ephemeral, so users cannot update the app between releases. Once you have a
persistent keystore, enable the prepared signing path below.

### 4.1 Re-enable checklist

1. Create the keystore (§4.2) and configure the four secrets (§4.3).
2. In `.github/workflows/release.yml`:
   - uncomment the whole **"Configure persistent release signing"** step;
   - set `APK_VARIANT` from `"debug"` to `"release"` in the `env` block;
   - replace the temporary warning block in the release `body` with the
     signed-release wording (the step comments mark the exact spots).
3. Commit, tag, release. From then on APKs are release-signed with a stable
   identity and update in place.
4. **Transition note:** switching from debug-signed to release-signed changes the
   signing identity one final time — existing users must uninstall once more.

### 4.2 Create the keystore (once)

PowerShell, with JDK 17's `keytool` on `PATH`:

```powershell
keytool -genkeypair -v -keystore calculatrix-release.keystore `
  -alias calculatrix -keyalg RSA -keysize 2048 -validity 10000
```

### 4.3 Configure GitHub Secrets

Repository secrets (*Settings → Secrets and variables → Actions*):

| Secret | Value |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | Base64 of your release keystore file |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore (store) password |
| `ANDROID_KEY_ALIAS` | Key alias, e.g. `calculatrix` |
| `ANDROID_KEY_PASSWORD` | Key password |

Upload them, then delete the temporary Base64 file:

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes("calculatrix-release.keystore")) |
  Set-Content keystore.b64 -NoNewline
gh secret set ANDROID_KEYSTORE_BASE64 --body (Get-Content keystore.b64 -Raw)
gh secret set ANDROID_KEYSTORE_PASSWORD   # prompts securely
gh secret set ANDROID_KEY_ALIAS --body "calculatrix"
gh secret set ANDROID_KEY_PASSWORD        # prompts securely
Remove-Item keystore.b64
```

Rules:

- **Back up the keystore and passwords offline.** Losing them means you can never
  ship an in-place update to existing users again.
- Never commit the keystore or passwords (`*.jks` / `*.keystore` are gitignored).
- Use the **same** keystore for every release so the signing identity is stable.
- When enabled, the workflow decodes the keystore to the repo root on the runner
  and appends a `[bundle.android]` section to `Dioxus.toml` at build time.
  Passwords are masked in logs by the runner; the generated Gradle project (which
  contains them) stays under `target/` and is never uploaded.

Note: the generated Gradle config uses `versionCode = 1` for every build
(dioxus-cli 0.7.10 behavior). Sideloading updates work because the signature is
stable; a Play Store submission would need an increasing `versionCode` later.

## 5. Local Windows desktop build (PowerShell)

```powershell
# From the repository root. rustup installs the pinned toolchain automatically.
rustup show
cargo install dioxus-cli --locked --version 0.7.10   # once; must match the dioxus crate

.\scripts\build-windows.ps1
```

The script runs `dx build --platform desktop --release` in `apps/calculator-ui`,
verifies the output and writes `dist\Calculatrix-windows-x86_64.zip`.

Manual equivalent and output locations:

```powershell
cd apps\calculator-ui
dx build --platform desktop --release --cargo-args="--locked"
# Executable + assets (this whole folder is the distributable):
#   target\dx\calculator-ui\release\windows\app\calculatrix.exe
#   target\dx\calculator-ui\release\windows\app\assets\
```

Do not ship the `.exe` alone — the `assets` folder must sit next to it.

**WebView2:** the app renders through the Microsoft Edge WebView2 Runtime
(Evergreen). It is preinstalled on Windows 11 and on up-to-date Windows 10. If
the app fails to start on a clean machine, install the runtime from
<https://developer.microsoft.com/microsoft-edge/webview2/>. A future installer
(`dx bundle --platform desktop` → NSIS `.exe` / WiX `.msi`) can bootstrap WebView2
automatically via `[bundle.windows] webview_install_mode`; the portable ZIP is the
supported distribution for now.

## 6. Local Android build on Windows (PowerShell)

### 6.1 One-time setup

1. **JDK 17** (matches CI's Temurin 17):

   ```powershell
   winget install EclipseAdoptium.Temurin.17.JDK
   ```

2. **Android SDK command-line tools.** Download "Command line tools only" for
   Windows from <https://developer.android.com/studio> and extract so that you
   have `C:\Android\Sdk\cmdline-tools\latest\bin\sdkmanager.bat`. Avoid paths with
   spaces (older SDK tooling breaks on them). The Android Studio SDK
   (`$env:LOCALAPPDATA\Android\Sdk`) works too.

3. **Environment variables** (session values shown; persist them via your
   PowerShell profile or *System → Environment variables*):

   ```powershell
   $env:ANDROID_HOME = "C:\Android\Sdk"
   $env:NDK_HOME     = "$env:ANDROID_HOME\ndk\27.2.12479018"
   $jdk = Get-ChildItem "C:\Program Files\Eclipse Adoptium" -Directory |
     Where-Object Name -like "jdk-17*" | Select-Object -First 1
   $env:JAVA_HOME = $jdk.FullName
   $env:Path = "$env:JAVA_HOME\bin;$env:ANDROID_HOME\platform-tools;$env:Path"
   ```

4. **Install everything else** (SDK platform 35, build-tools 35.0.0,
   NDK 27.2.12479018, Rust Android targets, Dioxus CLI 0.7.10):

   ```powershell
   .\scripts\android-setup.ps1
   ```

   This is the Windows equivalent of `scripts/android-setup.sh` (which is for
   Linux/macOS; run it under Git Bash or WSL only if you prefer).

### 6.2 Verify the toolchain

```powershell
rustup show                       # active toolchain = 1.100.1 (rust-toolchain.toml)
rustup target list --installed    # aarch64-linux-android, x86_64-linux-android, armv7-linux-androideabi
dx --version                      # dioxus-cli 0.7.10
java -version                     # openjdk 17
& "$env:ANDROID_HOME\cmdline-tools\latest\bin\sdkmanager.bat" --list_installed
cd apps\calculator-ui; dx doctor; cd ..\..
```

### 6.3 Build each architecture

```powershell
.\scripts\build-android.ps1 -Abi arm64-v8a
.\scripts\build-android.ps1 -Abi x86_64
.\scripts\build-android.ps1 -Abi armeabi-v7a
```

Each invocation builds, verifies the APK's ABI and copies it to
`dist\Calculatrix-android-<abi>-debug.apk`. Manual equivalent:

```powershell
cd apps\calculator-ui
dx build --platform android --target aarch64-linux-android --cargo-args="--locked"
# APK (debug variant):
#   target\dx\calculator-ui\debug\android\app\app\build\outputs\apk\debug\app-debug.apk
```

You can also pass `-Release` **without any signing config**: the Rust code is then
built with release optimizations, but `dx` still runs Gradle `assembleDebug`, so
the APK lands in the `debug` output directory under the `release` platform folder
(the script detects this automatically):

```powershell
.\scripts\build-android.ps1 -Abi arm64-v8a -Release
# APK (debug variant, release-optimized code):
#   target\dx\calculator-ui\release\android\app\app\build\outputs\apk\debug\app-debug.apk
```

For a **release-signed** local APK (once you have a keystore, §4), add a
`[bundle.android]` section to `apps/calculator-ui/Dioxus.toml` pointing at your
keystore, place the keystore at the repo root, then run the same `-Release`
command; the APK will appear in `...\outputs\apk\release\app-release.apk`.
Never commit that section or the keystore.

Install on a device or emulator:

```powershell
& "$env:ANDROID_HOME\platform-tools\adb.exe" install -r dist\Calculatrix-android-arm64-v8a-debug.apk
```

Note: `dx` shares one Gradle project across ABIs; `build-android.ps1` clears the
staged `jniLibs` before each build so an APK never accidentally contains multiple
ABIs. CI enforces the same invariant with an explicit ABI check.

## 7. Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `Failed to find package 'tools'` in `setup-android` | The old `setup-android@v3` requested the deprecated `tools` SDK package, removed by Google in Sept 2026. This repo uses `@v4` with `packages: 'platform-tools'`. |
| `Android linker not found ... set ANDROID_NDK_HOME` | `NDK_HOME`/`ANDROID_NDK_HOME` missing or pointing at the wrong NDK. Set it to `<sdk>\ndk\27.2.12479018`. |
| `sdkmanager` / Gradle fail with `Could not find or load main class Files` | SDK path contains spaces. Use `C:\Android\Sdk`. |
| Gradle complains about Java / `Unsupported class file major version` | Wrong JDK. Gradle 9.1 + AGP 8.7 need JDK 17; check `JAVA_HOME` and `java -version`. |
| `dx` errors about config keys or behaves differently | CLI/crate version mismatch. Install exactly `dioxus-cli 0.7.10` (`cargo install dioxus-cli --locked --version 0.7.10`). |
| No APK in `.../apk/release/` after `--release` | No `[bundle.android]` signing config, so dx ran `assembleDebug`. Look in `.../apk/debug/` (this is the expected behavior in the current unsigned mode, §0) or configure signing (§4). |
| APK contains several `lib/<abi>` folders | Stale `jniLibs` from an earlier local build of another ABI. Use `build-android.ps1` (it cleans them); CI fails such APKs. |
| Gradle failure with little output | Reproduce with full diagnostics: `cd target\dx\calculator-ui\debug\android\app; .\gradlew.bat assembleDebug --stacktrace --info`. |
| macOS CI job stuck "Queued" for a long time | GitHub macOS runner capacity, unrelated to the Android build. The other jobs still run. |
| Windows app does not start on a clean PC | Install the WebView2 Evergreen Runtime (§5). |
| Release job fails with "Tag ... does not match workspace version" | Bump `[workspace.package] version` in `Cargo.toml` to match the tag, update `Cargo.lock`, re-tag. |
| `INSTALL_FAILED_UPDATE_INCOMPATIBLE` when installing a new release | Signatures differ (unsigned mode uses a fresh key per release, §0). Uninstall the old version first. |

## 8. Historical note: the Android CI failure (fixed)

The first run of the current Android job (CI #12, Dec 24 2026) failed at
`android-actions/setup-android@v3`, before any compilation: v3 installs the
deprecated `tools` SDK package by default, Google stopped serving it in
September 2026, and `sdkmanager` exited with code 1
("Warning: Failed to find package 'tools'"). Upstream fixed this in
`setup-android@v4` (issue #537 / PR #538). The workflows here use `@v4` with an
explicit `cmdline-tools-version` pin and `packages: 'platform-tools'`, then
install the pinned platform/build-tools/NDK explicitly. JDK, NDK, SDK, Rust and
Dioxus CLI versions were left unchanged.