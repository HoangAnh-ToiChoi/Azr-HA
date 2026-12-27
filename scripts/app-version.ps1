# Keeps the "Azr-HA" row in Windows' list of installed apps in step with the
# build that is really installed. The installer writes that row once; the gate
# only copies files, so without this the row stays at the installer's version.
#   . scripts\app-version.ps1            load the functions
#   scripts\app-version.ps1 -Update      write the row for the installed build
# Goes through WMI: a program started from a packaged app (Claude) may only see
# a private copy of HKCU, and Windows Settings would never show the change.
param([switch]$Update, [string]$Target = 'D:\DATA\Azr-HA')

$script:Hku = [uint32]2147483651
$script:Row = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6E0B7C2A-4F1D-4C8B-9A3E-2D5F8B1C7A40}_is1'

# "v0.1.14" and the time azr.exe was built -> "0.1.14 (25/12 17:38)";
# "vip-pro-4" -> "vip pro 4 (...)", the name of the release on GitHub
function Get-AzrVersion([string]$Tag, [datetime]$Built) {
    $number = if ($Tag -match '^v?(\d+(\.\d+)+)') { $Matches[1] }
        elseif ($Tag -match '^vip-pro(-\d+)?$') { $Tag.Replace('-', ' ') }
        else { '0.0.0' }
    '{0} ({1})' -f $number, $Built.ToString('dd/MM HH:mm', [Globalization.CultureInfo]::InvariantCulture)
}

function Get-RowValue([string]$Key, [string]$Name) {
    (Invoke-CimMethod -Namespace root\default -ClassName StdRegProv -MethodName GetStringValue -Arguments @{
        hDefKey = $script:Hku; sSubKeyName = $Key; sValueName = $Name }).sValue
}

# True when the row exists and now holds both values. Never creates the row:
# without the installer there is nothing to uninstall.
function Set-AppRow([string]$Key, [string]$Version, [datetime]$Installed) {
    if (-not (Get-RowValue $Key 'DisplayName')) { return $false }
    $values = @{
        DisplayVersion = $Version
        InstallDate    = $Installed.ToString('yyyyMMdd', [Globalization.CultureInfo]::InvariantCulture)
    }
    foreach ($name in $values.Keys) {
        $null = Invoke-CimMethod -Namespace root\default -ClassName StdRegProv -MethodName SetStringValue -Arguments @{
            hDefKey = $script:Hku; sSubKeyName = $Key; sValueName = $name; sValue = $values[$name] }
        if ((Get-RowValue $Key $name) -ne $values[$name]) { return $false }
    }
    $true
}

# Only a label: a failure is reported and never stops an install or a rollback.
function Update-AppVersion([string]$Target) {
    try {
        $tag = & git -C (Split-Path -Parent $PSScriptRoot) describe --tags --abbrev=0
        $version = Get-AzrVersion $tag (Get-Item (Join-Path $Target 'azr.exe')).LastWriteTime
        $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        if (Set-AppRow "$sid\$script:Row" $version (Get-Date)) { Write-Host "Windows app list: Azr-HA $version" }
        else { Write-Host 'Windows app list: not updated (no Azr-HA row, or it could not be written)' }
    } catch { Write-Host "Windows app list: not updated ($($_.Exception.Message))" }
}

if ($Update) { Update-AppVersion $Target }
