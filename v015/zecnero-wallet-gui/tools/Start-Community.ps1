# Launch the portable Windows alpha with its own application and WebView2 data.
[CmdletBinding()]
param(
    [ValidateSet('A','B')]
    [string]$Profile = 'A'
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'zecnero-wallet-gui.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw 'Extract the entire Windows archive first. Place the launcher beside zecnero-wallet-gui.exe.'
}
$base = Join-Path $env:LOCALAPPDATA ("ZecMail-Community-Alpha-" + $Profile)
if (!(Test-Path -LiteralPath $base)) {
    $root = (New-Item -ItemType Directory -Path $base).FullName
    $id = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
    & "$env:SystemRoot\System32\icacls.exe" $root /inheritance:r /grant:r "*$($id.Value):(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Failed to create private test profile.' }
}
if ((Get-Item -LiteralPath $base -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    throw 'Use a local, private test profile.'
}
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = $exe
$start.WorkingDirectory = $PSScriptRoot
$start.UseShellExecute = $false
$start.EnvironmentVariables['ZECNERO_GUI_CONFIG_DIR'] = Join-Path $base 'config'
$start.EnvironmentVariables['ZECNERO_GUI_WALLET_DIR'] = Join-Path $base 'wallets'
$start.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = Join-Path $base 'webview'
Write-Host "ZecMail Community Alpha profile $Profile in $base"
Write-Host 'Use a disposable wallet only. No relay is selected by default.'
[System.Diagnostics.Process]::Start($start) | Out-Null
