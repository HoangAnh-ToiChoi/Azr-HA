# powershell -File scripts\app-version.tests.ps1   (uses its own registry key, removed at the end)
. (Join-Path $PSScriptRoot 'app-version.ps1')
$script:failed = 0
function Check([string]$What, $Got, $Want) {
    if ($Got -ceq $Want) { "ok    $What" } else { $script:failed++; "FAIL  ${What}: got '$Got', want '$Want'" }
}
$built = [datetime]'2026-12-25T17:38:12'
Check 'the row shows the tag and when it was built' (Get-AzrVersion 'v0.1.14' $built) '0.1.14 (25/12 17:38)'
Check 'two builds of one tag look different' ((Get-AzrVersion 'v0.1.14' $built) -eq (Get-AzrVersion 'v0.1.14' $built.AddMinutes(1))) $false
Check 'a vip pro release keeps its name' (Get-AzrVersion 'vip-pro-4' $built) 'vip pro 4 (25/12 17:38)'
Check 'no tag still gives a version' (Get-AzrVersion '' $built) '0.0.0 (25/12 17:38)'

$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$key = "$sid\Software\Azr-HA-test-$PID"
$reg = @{ Namespace = 'root\default'; ClassName = 'StdRegProv' }
$at = @{ hDefKey = [uint32]2147483651; sSubKeyName = $key }
Check 'a missing row is not created' (Set-AppRow $key '1' $built) $false
Check 'and stays missing' (Get-RowValue $key 'DisplayVersion') $null
try {
    $null = Invoke-CimMethod @reg -MethodName CreateKey -Arguments $at
    $null = Invoke-CimMethod @reg -MethodName SetStringValue -Arguments ($at + @{ sValueName = 'DisplayName'; sValue = 'Azr-HA' })
    Check 'installing updates the row' (Set-AppRow $key '0.1.14 (25/12 17:38)' $built) $true
    Check 'version is written' (Get-RowValue $key 'DisplayVersion') '0.1.14 (25/12 17:38)'
    Check 'date is written' (Get-RowValue $key 'InstallDate') '20261225'
    Check 'the name is left alone' (Get-RowValue $key 'DisplayName') 'Azr-HA'
} finally { $null = Invoke-CimMethod @reg -MethodName DeleteKey -Arguments $at }
if ($script:failed) { exit 1 }
