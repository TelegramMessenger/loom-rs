[CmdletBinding()]
param(
    [string[]] $Checks = @('--access'),
    [string] $App,
    [string] $Out,
    [string] $Guest = 'guest.ps1',
    [hashtable] $Beside = @{},
    [switch] $Window,
    [int] $Minutes = 30
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$work = Join-Path $root 'target\sandbox'
if (-not $App) { $App = Join-Path $root 'target\app\bin\x64\Release' }
if (-not $Out) { $Out = Join-Path $work 'out' }
$App = (Resolve-Path $App).Path
if (-not (Test-Path (Join-Path $App 'LoomApp.exe'))) { throw "no LoomApp.exe in ${App}: build the test app first" }
if (-not $Window -and -not (Get-Command winapp -ErrorAction SilentlyContinue)) { throw 'winapp is not installed: winget install Microsoft.WinAppCli' }
$env:WINAPP_CLI_TELEMETRY_OPTOUT = '1'

$id = '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}'

function Get-Sandboxes {
    [regex]::Matches(((wsb list) -join ' '), $id) | ForEach-Object Value
}

function Stop-Sandbox([string] $sandbox) {
    foreach ($attempt in 1..3) {
        wsb stop --id $sandbox 2>&1 | Out-Null
        if ($LASTEXITCODE -eq 0) { return $true }
        $listed = wsb list 2>&1
        if ($LASTEXITCODE -eq 0 -and ($listed -join ' ') -notmatch $sandbox) { return $true }
        Start-Sleep -Seconds 2
    }
    $false
}

function Get-Clients {
    Get-Process WindowsSandbox* -ErrorAction SilentlyContinue | Where-Object Name -ne 'WindowsSandboxServer'
}

function Wait-NoSandbox {
    $closing = (Get-Date).AddSeconds(20)
    while ((Get-Sandboxes) -or (Get-Clients)) {
        if ((Get-Date) -ge $closing) { throw 'Windows Sandbox is already running, perhaps for someone else: wait until it closes' }
        Start-Sleep -Seconds 1
    }
}

function Close-LeftClients {
    $left = @(Get-Clients | Where-Object StartTime -ge $begun)
    if (-not $left) { return }
    $left | Wait-Process -Timeout 60 -ErrorAction SilentlyContinue
    $listed = wsb list 2>&1
    if ($LASTEXITCODE -eq 0 -and ($listed -join ' ') -notmatch $id) {
        $left | Where-Object HasExited -eq $false | Stop-Process -Force -PassThru -ErrorAction SilentlyContinue | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue
    }
}

function Reset-Sandbox($failure) {
    Write-Warning "Windows Sandbox did not start, trying once more: $failure"
    Close-LeftClients
    Wait-NoSandbox
}

function Invoke-Winapp([string[]] $Arguments, [switch] $Quiet, [scriptblock] $Meanwhile) {
    $start = [Diagnostics.ProcessStartInfo]::new((Get-Command winapp).Source)
    $Arguments | ForEach-Object { $start.ArgumentList.Add($_) }
    $start.RedirectStandardOutput = $start.RedirectStandardError = $Quiet
    $run = [Diagnostics.Process]::Start($start)
    if ($Quiet) {
        $run.BeginOutputReadLine()
        $run.BeginErrorReadLine()
    }
    while (-not $run.WaitForExit(10000)) {
        if ((Get-Date) -ge $deadline) {
            $run.Kill($true)
            return 'no answer in time'
        }
        if ($Meanwhile) { & $Meanwhile | Out-Null }
    }
    $run.ExitCode
}

function Use-Winapp {
    $code = Invoke-Winapp $args
    if ($code -ne 0) { throw "winapp $($args -join ' ') failed: $code" }
}

Wait-NoSandbox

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

$exit = 0
$sandbox = $null
$clients = @()
$running = Join-Path $work 'running.txt'
Remove-Item $running -ErrorAction SilentlyContinue
$deadline = (Get-Date).AddMinutes($Minutes)
Wait-NoSandbox
$begun = Get-Date
try {
    if ($Window) {
        $Out = (Resolve-Path $Out).Path
        $inside = 'C:\Loom'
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
      <SandboxFolder>$inside\app</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$PSScriptRoot</HostFolder>
      <SandboxFolder>$inside\guest</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$Out</HostFolder>
      <SandboxFolder>$inside\out</SandboxFolder>
      <ReadOnly>false</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File $inside\guest\logon.ps1 -Guest $Guest</Command>
  </LogonCommand>
</Configuration>
"@
        $wsb = Join-Path $work 'run.wsb'
        Set-Content -LiteralPath $wsb -Value $configuration -Encoding utf8
        foreach ($attempt in 1..2) {
            $started = (wsb start --raw --config $configuration) -join ' '
            $sandbox = [regex]::Match($started, $id).Value
            if ($sandbox -or $attempt -eq 2) { break }
            Reset-Sandbox $started
        }
        if (-not $sandbox) { throw "wsb could not start a sandbox: $started" }
        Set-Content -LiteralPath $running -Value $sandbox
        Start-Process -FilePath wsb -ArgumentList 'connect', '--id', $sandbox -WindowStyle Hidden
        $connected = (Get-Date).AddMinutes(1)
        $missing = 0
        $done = Join-Path $Out 'done.txt'
        while (-not (Test-Path $done) -and (Get-Date) -lt $deadline) {
            Start-Sleep -Seconds 5
            if ((Get-Date) -lt $connected) { $clients = @(Get-Clients | ForEach-Object Id) }
            $missing = if ((Get-Sandboxes) -contains $sandbox) { 0 } else { $missing + 1 }
            if ($missing -ge 3) { break }
        }
        if (Test-Path $done) {
            $closing = (Get-Date).AddMinutes(1)
            while ((Get-Sandboxes) -contains $sandbox -and (Get-Date) -lt $closing) {
                Start-Sleep -Seconds 5
            }
        }
        else {
            $exit = if ((Get-Date) -ge $deadline) { "no answer in $Minutes minutes" } else { 'the sandbox closed before the checks were done' }
        }
    }
    else {
        $inside = 'C:\WinApp\work'
        foreach ($attempt in 1..2) {
            $pushed = 'interrupted'
            try {
                $pushed = Invoke-Winapp 'target', 'push', 'sandbox', $staged, 'app'
            }
            finally {
                $new = @(Get-Sandboxes)
                if ($new.Count -eq 1) {
                    $sandbox = $new[0]
                    Set-Content -LiteralPath $running -Value $sandbox
                }
            }
            if ($pushed -eq 0 -or $new -or $attempt -eq 2 -or (Get-Date) -ge $deadline) { break }
            Reset-Sandbox $pushed
        }
        if ($pushed -ne 0) { throw "winapp target push sandbox $staged app failed: $pushed" }
        if (-not $sandbox) { throw "can't tell which sandbox winapp started: $new" }
        $env:WINAPP_EXPECT_SANDBOX = $sandbox
        Use-Winapp target push sandbox $PSScriptRoot guest
        Use-Winapp target exec sandbox '--' powershell.exe -NoProfile -Command "Remove-Item $inside\out -Recurse -Force -ErrorAction SilentlyContinue; Set-Culture en-US; exit 0"
        $pull = 'target', 'pull', 'sandbox', 'out', $Out
        $exit = Invoke-Winapp 'target', 'exec', 'sandbox', '--cwd', $inside, '--', 'powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$inside\guest\$Guest", '-App', "$inside\app", '-Out', "$inside\out" -Meanwhile { Invoke-Winapp $pull -Quiet }
        $deadline = (Get-Date).AddMinutes(2)
        Use-Winapp @pull
    }
}
finally {
    Remove-Item Env:WINAPP_EXPECT_SANDBOX -ErrorAction SilentlyContinue
    $stopped = -not $sandbox -or (Stop-Sandbox $sandbox)
    Get-Clients | Where-Object Id -in $clients | Stop-Process -Force -ErrorAction SilentlyContinue
    if ($stopped) {
        Close-LeftClients
        Remove-Item $running -ErrorAction SilentlyContinue
    }
    else { Write-Warning "sandbox $sandbox could not be stopped: wsb stop --id $sandbox" }
}

if ($exit -ne 0) { "the run ended early: $exit" }
Get-Content -LiteralPath (Join-Path $Out 'runs.txt') -ErrorAction SilentlyContinue
foreach ($log in Get-ChildItem $Out -Filter 'check-*.txt') {
    "== $($log.Name)"
    Get-Content -LiteralPath $log.FullName | Select-String -Pattern 'WRONG|UNHANDLED|FAILED|ALL RIGHT|skipped' | ForEach-Object { $_.Line }
}
