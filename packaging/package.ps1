# Build the release exe and zip it with the Vietnamese guide into dist/.
# Usage (from the repo root):  powershell -ExecutionPolicy Bypass -File packaging\package.ps1 [-SkipTests]
param([switch]$SkipTests)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $SkipTests) {
    cargo test --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
}
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$stage = Join-Path $root 'dist\stage'
$zip = Join-Path $root "dist\NotiYouTube-$version-windows-x64.zip"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item target\release\NotiYouTube.exe $stage
Copy-Item packaging\HUONG-DAN.txt $stage
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
Remove-Item -Recurse -Force $stage

# Release assets for the in-app updater: NotiYouTube.exe + NotiYouTube.exe.sha256 (sha256sum format).
$release = Join-Path $root 'dist\release'
New-Item -ItemType Directory -Force $release | Out-Null
Copy-Item target\release\NotiYouTube.exe (Join-Path $release 'NotiYouTube.exe') -Force
$exeHash = (Get-FileHash (Join-Path $release 'NotiYouTube.exe') -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText((Join-Path $release 'NotiYouTube.exe.sha256'), "$exeHash  NotiYouTube.exe`n")
Copy-Item $zip $release -Force

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash
Write-Host "Packaged $zip"
Write-Host "SHA256 $hash"
Write-Host "Release assets in $release (upload all three files)"
