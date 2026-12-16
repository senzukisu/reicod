# Builds dist\ReiCod-Setup-<version>.exe and a portable zip.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\release.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

cargo build --release -p reicod-app
if ($LASTEXITCODE) { exit $LASTEXITCODE }
# the installer embeds target\release\reicod.exe, so it goes second
cargo build --release -p reicod-setup
if ($LASTEXITCODE) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\reicod-setup.exe "dist\ReiCod-Setup-$version.exe" -Force

# portable: the exe plus an empty data folder, so settings stay next to it
$portable = "dist\ReiCod-$version-portable"
Remove-Item -Recurse -Force $portable -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$portable\data" | Out-Null
Copy-Item target\release\reicod.exe $portable
Copy-Item LICENSE $portable -ErrorAction SilentlyContinue
Compress-Archive -Path "$portable\*" -DestinationPath "dist\ReiCod-$version-portable.zip" -Force

Get-ChildItem dist -File | Format-Table Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } }
