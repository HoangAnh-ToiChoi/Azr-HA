# Release files from a build.ps1 portable zip:
#   dist\release\Azr-HA-Setup-Windows11-x64.exe   (installer, scripts\installer-ha.iss)
#   dist\release\Azr-HA-Windows-x64-Portable.zip  (portable, now with the VC++ runtime DLLs)
# azr.exe needs VCRUNTIME140(_1).dll; machines without the VC++ Redistributable could not
# start the portable build, so both packages carry the app-local redistributable DLLs.
param(
    [Parameter(Mandatory)][string]$Zip,
    [string]$Iscc = 'D:\data\InnoSetup6\ISCC.exe',
    # Shown in Windows' app list, e.g. 'vip pro 4'.
    [string]$Version = '0.1.13'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$out = Join-Path $root 'dist\release'
$stage = Join-Path $root 'dist\release-stage'
foreach ($d in $out, $stage) { if (Test-Path $d) { Remove-Item $d -Recurse -Force }; New-Item -ItemType Directory $d | Out-Null }

Expand-Archive $Zip $stage
$app = (Get-ChildItem $stage -Recurse -Filter azr.exe | Select-Object -First 1).DirectoryName

$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC" -Recurse -Directory -Filter 'Microsoft.VC14*.CRT' |
    Where-Object { $_.FullName -match '\\x64\\' -and $_.FullName -notmatch 'onecore|debug' } |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $crt) { throw 'VC++ redistributable folder not found (Visual Studio Build Tools)' }
foreach ($dll in 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item (Join-Path $crt.FullName $dll) $app }
Copy-Item (Join-Path $root 'assets\azr.ico') $app

& $Iscc /Q "/DPayloadDir=$app" "/DOutputPath=$out" "/DAppVer=$Version" (Join-Path $PSScriptRoot 'installer-ha.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }

Compress-Archive -Path $app -DestinationPath (Join-Path $out 'Azr-HA-Windows-x64-Portable.zip')
Remove-Item $stage -Recurse -Force
Get-ChildItem $out | ForEach-Object {
    '{0}  {1:N1} MB  sha256={2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
}
