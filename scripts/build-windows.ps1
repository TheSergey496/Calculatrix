#Requires -Version 5.1
# Builds the release Windows desktop app and packages the portable ZIP used by
# the release pipeline. See docs/building.md.
#
#   .\scripts\build-windows.ps1
#
# Output: dist\Calculatrix-windows-x86_64.zip
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

Push-Location (Join-Path $root 'apps\calculator-ui')
try {
    & dx build --platform desktop --release --cargo-args=--locked
    if ($LASTEXITCODE -ne 0) { throw 'dx build failed.' }
}
finally { Pop-Location }

$exe = @(Get-ChildItem -Path (Join-Path $root 'target\dx') -Recurse -Filter calculatrix.exe |
    Where-Object { $_.FullName -like '*\release\windows\app\calculatrix.exe' })
if ($exe.Count -ne 1) { throw "Expected exactly one release calculatrix.exe under target/dx, found $($exe.Count)." }
if ($exe[0].Length -le 0) { throw "Release executable is empty: $($exe[0].FullName)" }
$appDir = $exe[0].Directory.FullName
$assets = Join-Path $appDir 'assets'
if (-not (Test-Path $assets)) { throw "Assets directory missing: $assets" }

$dist = Join-Path $root 'dist'
$stage = Join-Path $dist 'windows-x86_64'
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item $exe[0].FullName $stage
Copy-Item $assets (Join-Path $stage 'assets') -Recurse
Copy-Item (Join-Path $root 'LICENSE-MIT'), (Join-Path $root 'LICENSE-APACHE') $stage
@"
Calculatrix (Windows x86_64, portable)

Run calculatrix.exe. Keep the assets folder next to the executable.

Requirement: Microsoft Edge WebView2 Runtime (Evergreen).
It is preinstalled on Windows 11 and on up-to-date Windows 10.
If the app does not start, install it from:
https://developer.microsoft.com/microsoft-edge/webview2/

License: MIT OR Apache-2.0 (see LICENSE-MIT / LICENSE-APACHE).
Source: https://github.com/TheSergey496/Calculatrix
"@ | Set-Content -Path (Join-Path $stage 'README.txt') -Encoding utf8

$zip = Join-Path $dist 'Calculatrix-windows-x86_64.zip'
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
$item = Get-Item $zip
if ($item.Length -le 0) { throw 'ZIP archive is empty.' }
Write-Host "Packaged $zip ($($item.Length) bytes)"