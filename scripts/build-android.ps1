#Requires -Version 5.1
# Builds Calculatrix for one Android ABI from PowerShell, verifies the APK and
# copies it to dist/ with an architecture-specific name. See docs/building.md.
#
#   .\scripts\build-android.ps1 -Abi arm64-v8a
#   .\scripts\build-android.ps1 -Abi x86_64 -Release
#
# -Release produces a release-signed APK only if a [bundle.android] signing config
# exists in apps/calculator-ui/Dioxus.toml; otherwise dx falls back to assembleDebug
# (this is dioxus-cli behavior, not a bug in this script).
param(
    [ValidateSet('arm64-v8a', 'x86_64', 'armeabi-v7a')]
    [string]$Abi = 'arm64-v8a',
    [switch]$Release
)
$ErrorActionPreference = 'Stop'

$triples = @{
    'arm64-v8a'   = 'aarch64-linux-android'
    'x86_64'      = 'x86_64-linux-android'
    'armeabi-v7a' = 'armv7-linux-androideabi'
}
$triple = $triples[$Abi]
$root = Split-Path -Parent $PSScriptRoot
$profileDir = if ($Release) { 'release' } else { 'debug' }

# dx shares one Gradle project across ABIs (target/dx/<pkg>/<profile>/android).
# Remove previously staged jniLibs so the APK contains only the requested ABI.
Get-ChildItem (Join-Path $root 'target\dx') -Directory -ErrorAction SilentlyContinue | ForEach-Object {
    $jni = Join-Path $_.FullName "$profileDir\android\app\app\src\main\jniLibs"
    if (Test-Path $jni) { Remove-Item $jni -Recurse -Force }
}

Push-Location (Join-Path $root 'apps\calculator-ui')
try {
    $dxArgs = @('build', '--platform', 'android', '--target', $triple, '--cargo-args=--locked')
    if ($Release) { $dxArgs += '--release' }
    & dx @dxArgs
    if ($LASTEXITCODE -ne 0) { throw "dx build failed for $triple." }
}
finally { Pop-Location }

$all = @(Get-ChildItem -Path (Join-Path $root 'target\dx') -Recurse -Filter '*.apk' |
    Where-Object { $_.FullName -like '*\outputs\apk\debug\*.apk' -or $_.FullName -like '*\outputs\apk\release\*.apk' })
$preferred = @($all | Where-Object { $_.FullName -like "*\outputs\apk\$profileDir\*.apk" })
if ($preferred.Count -eq 1) {
    $apk = $preferred[0]
}
elseif ($all.Count -eq 1) {
    $apk = $all[0]
    Write-Warning "dx produced a different variant than requested; using $($apk.FullName)."
}
else {
    throw "Expected exactly one APK under target/dx, found $($all.Count). The build did not produce a usable APK."
}
if ($apk.Length -le 0) { throw "APK is empty: $($apk.FullName)" }

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($apk.FullName)
try {
    $libAbis = @($zip.Entries |
        Where-Object { $_.FullName -like 'lib/*/*' } |
        ForEach-Object { ($_.FullName -split '/')[1] } |
        Sort-Object -Unique)
}
finally { $zip.Dispose() }
if (($libAbis -join ',') -ne $Abi) {
    throw "APK contains ABIs [$($libAbis -join ',')], expected exactly [$Abi]."
}

$variant = Split-Path (Split-Path $apk.FullName -Parent) -Leaf
$suffix = if ($variant -eq 'debug') { '-debug' } else { '' }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$out = Join-Path $dist "Calculatrix-android-$Abi$suffix.apk"
Copy-Item $apk.FullName $out -Force
Write-Host "Verified $Abi APK ($variant): $out ($($apk.Length) bytes)"