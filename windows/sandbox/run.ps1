[CmdletBinding()]
param(
    [string[]] $Checks = @('--access'),
    [string] $App,
    [string] $Out,
    [string] $Guest = 'guest.ps1',
    [hashtable] $Beside = @{}
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$work = Join-Path $root 'target\sandbox'
if (-not $App) { $App = Join-Path $root 'target\app\bin\x64\Release' }
if (-not $Out) { $Out = Join-Path $work 'out' }
$App = (Resolve-Path $App).Path
if (-not (Test-Path (Join-Path $App 'LoomApp.exe'))) { throw "no LoomApp.exe in ${App}: build the test app first" }
if (-not (Get-Command winapp -ErrorAction SilentlyContinue)) { throw 'winapp is not installed: winget install Microsoft.WinAppCli' }
$env:WINAPP_CLI_TELEMETRY_OPTOUT = '1'

function Get-Sandboxes {
    [regex]::Matches(((wsb list) -join ' '), '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}') | ForEach-Object Value
}

function Invoke-Winapp {
    & winapp @args
    if ($LASTEXITCODE -ne 0) { throw "winapp $($args -join ' ') failed with $LASTEXITCODE" }
}

if ((Get-Sandboxes) -or (Get-Process WindowsSandbox* -ErrorAction SilentlyContinue | Where-Object Name -ne 'WindowsSandboxServer')) {
    throw 'Windows Sandbox is already running, perhaps for someone else: wait until it closes'
}

$staged = Join-Path $work 'app'
robocopy $App $staged /MIR /XF check*.txt check-*.png /XD @($Beside.Keys) /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed with $LASTEXITCODE" }
foreach ($name in $Beside.Keys) {
    robocopy (Resolve-Path $Beside[$name]).Path (Join-Path $staged $name) /MIR /XF check*.txt check-*.png /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "robocopy failed with $LASTEXITCODE" }
}
foreach ($folder in @($staged) + @($Beside.Keys | ForEach-Object { Join-Path $staged $_ })) {
    foreach ($name in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
        Copy-Item -LiteralPath (Join-Path $env:WINDIR "System32\$name") -Destination $folder -Force
    }
}
Set-Content -LiteralPath (Join-Path $staged 'sandbox-checks.txt') -Value $Checks -Encoding utf8

if (Test-Path $Out) { Remove-Item $Out -Recurse -Force }
New-Item -ItemType Directory -Force $Out | Out-Null

$inside = 'C:\WinApp\work'
$exit = 0
try {
    Invoke-Winapp target push sandbox $staged app
    Invoke-Winapp target push sandbox $PSScriptRoot guest
    Invoke-Winapp target exec sandbox '--' powershell.exe -NoProfile -Command "Remove-Item $inside\out -Recurse -Force -ErrorAction SilentlyContinue; Set-Culture en-US; exit 0"
    & winapp target exec sandbox --cwd $inside '--' powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$inside\guest\$Guest" -App "$inside\app" -Out "$inside\out"
    $exit = $LASTEXITCODE
    Invoke-Winapp target pull sandbox out $Out
}
finally {
    foreach ($id in Get-Sandboxes) {
        wsb stop --id $id | Out-Null
    }
}

if ($exit -ne 0) { "the guest script ended with $exit" }
Get-Content -LiteralPath (Join-Path $Out 'runs.txt') -ErrorAction SilentlyContinue
foreach ($log in Get-ChildItem $Out -Filter 'check-*.txt') {
    "== $($log.Name)"
    Get-Content -LiteralPath $log.FullName | Select-String -Pattern 'WRONG|UNHANDLED|ALL RIGHT|skipped' | ForEach-Object { $_.Line }
}
