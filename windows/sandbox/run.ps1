[CmdletBinding()]
param(
    [string[]] $Checks = @('--access'),
    [string] $App,
    [string] $Out,
    [int] $Minutes = 30
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$work = Join-Path $root 'target\sandbox'
if (-not $App) { $App = Join-Path $root 'target\app\bin\x64\Release' }
if (-not $Out) { $Out = Join-Path $work 'out' }
$App = (Resolve-Path $App).Path
if (-not (Test-Path (Join-Path $App 'LoomApp.exe'))) { throw "no LoomApp.exe in ${App}: build the test app first" }

if (Get-Process WindowsSandbox* -ErrorAction SilentlyContinue) {
    throw 'Windows Sandbox is already running, perhaps for someone else: wait until it closes'
}

$staged = Join-Path $work 'app'
robocopy $App $staged /MIR /XF check*.txt check-*.png /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed with $LASTEXITCODE" }
foreach ($name in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
    Copy-Item -LiteralPath (Join-Path $env:WINDIR "System32\$name") -Destination $staged -Force
}
Set-Content -LiteralPath (Join-Path $staged 'sandbox-checks.txt') -Value $Checks -Encoding utf8

if (Test-Path $Out) { Remove-Item $Out -Recurse -Force }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path

$guest = 'C:\Loom'
$wsb = Join-Path $work 'run.wsb'
$configuration = @"
<Configuration>
  <Networking>Disable</Networking>
  <AudioInput>Disable</AudioInput>
  <VideoInput>Disable</VideoInput>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <PrinterRedirection>Disable</PrinterRedirection>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$staged</HostFolder>
      <SandboxFolder>$guest\app</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$PSScriptRoot</HostFolder>
      <SandboxFolder>$guest\guest</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$Out</HostFolder>
      <SandboxFolder>$guest\out</SandboxFolder>
      <ReadOnly>false</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File $guest\guest\guest.ps1</Command>
  </LogonCommand>
</Configuration>
"@
Set-Content -LiteralPath $wsb -Value $configuration -Encoding utf8

$started = Start-Process -FilePath WindowsSandbox.exe -ArgumentList "`"$wsb`"" -PassThru
$done = Join-Path $Out 'done.txt'
$deadline = (Get-Date).AddMinutes($Minutes)
while (-not (Test-Path $done) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Seconds 5
}

$closing = (Get-Date).AddMinutes(2)
while ((Get-Process WindowsSandbox* -ErrorAction SilentlyContinue) -and (Get-Date) -lt $closing) {
    Start-Sleep -Seconds 5
}
$left = Get-Process WindowsSandbox* -ErrorAction SilentlyContinue | Where-Object { $_.StartTime -ge $started.StartTime }
if ($left) { $left | Stop-Process -Force }

if (-not (Test-Path $done)) { throw "the sandbox gave no answer in $Minutes minutes; what it left is in $Out" }
Get-Content -LiteralPath (Join-Path $Out 'runs.txt')
foreach ($log in Get-ChildItem $Out -Filter 'check*.txt') {
    "== $($log.Name)"
    Get-Content -LiteralPath $log.FullName | Select-String -Pattern 'WRONG|UNHANDLED|ALL RIGHT|skipped' | ForEach-Object { $_.Line }
}
