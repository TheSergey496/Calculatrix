#Requires -Version 5.1
# Installs and verifies the Android toolchain Calculatrix targets, from PowerShell.
# Windows equivalent of scripts/android-setup.sh. See docs/building.md for the
# prerequisites (JDK 17 and Android SDK command-line tools) and environment setup.
# Baseline: minSdk 24, targetSdk/compileSdk 35, NDK 27.2.12479018, JDK 17.
$ErrorActionPreference = 'Stop'

$NdkVersion       = '27.2.12479018'
$Platform         = 'android-35'
$BuildTools       = '35.0.0'
$DioxusCliVersion = '0.7.10'

Write-Host '==> Rust targets'
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi
if ($LASTEXITCODE -ne 0) { throw 'rustup target add failed.' }

$sdk = $env:ANDROID_HOME
if (-not $sdk) { $sdk = $env:ANDROID_SDK_ROOT }
if (-not $sdk) {
    throw 'ANDROID_HOME is not set. Install Android Studio or the command-line SDK, then set it (docs/building.md).'
}

if (-not $env:JAVA_HOME) {
    Write-Warning 'JAVA_HOME is not set. sdkmanager and Gradle need JDK 17 (docs/building.md).'
}

$sdkmanager = Join-Path $sdk 'cmdline-tools\latest\bin\sdkmanager.bat'
if (-not (Test-Path $sdkmanager)) {
    $cmd = Get-Command sdkmanager.bat -ErrorAction SilentlyContinue
    if (-not $cmd) { $cmd = Get-Command sdkmanager -ErrorAction SilentlyContinue }
    if (-not $cmd) { throw 'sdkmanager not found. Install Android SDK command-line tools (docs/building.md).' }
    $sdkmanager = $cmd.Source
}

Write-Host '==> SDK components'
& $sdkmanager 'platform-tools' "platforms;$Platform" "build-tools;$BuildTools" "ndk;$NdkVersion"
if ($LASTEXITCODE -ne 0) { throw 'sdkmanager failed.' }

Write-Host '==> Environment (session values; persist them via your profile or system settings)'
Write-Host "`$env:ANDROID_HOME = '$sdk'"
Write-Host "`$env:NDK_HOME     = '$sdk\ndk\$NdkVersion'"
Write-Host "`$env:JAVA_HOME    = '<your JDK 17 home>'"
$env:NDK_HOME = Join-Path $sdk "ndk\$NdkVersion"

Write-Host '==> Dioxus CLI (must match the dioxus crate)'
cargo install dioxus-cli --locked --version $DioxusCliVersion
if ($LASTEXITCODE -ne 0) { throw 'cargo install dioxus-cli failed.' }

Write-Host '==> Java'
java -version
Write-Host 'Done. Build with: .\scripts\build-android.ps1 -Abi arm64-v8a'