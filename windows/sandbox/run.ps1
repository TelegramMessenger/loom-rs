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
$running = Join-Path $work 'running.txt'
if (-not $App) { $App = Join-Path $root 'target\app\bin\x64\Release' }
if (-not $Out) { $Out = Join-Path $work 'out' }
$App = (Resolve-Path $App).Path
if (-not (Test-Path (Join-Path $App 'LoomApp.exe'))) { throw "no LoomApp.exe in ${App}: build the test app first" }
if (-not (Get-Command wsb -ErrorAction SilentlyContinue)) { throw 'wsb is missing: turn on Windows Sandbox, on Windows 11 24H2 or later' }
if (-not $Window -and -not (Get-Command winapp -ErrorAction SilentlyContinue)) { throw 'winapp is not installed: winget install Microsoft.WinAppCli' }
$env:WINAPP_CLI_TELEMETRY_OPTOUT = '1'

$id = '[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}'

function Invoke-Wsb([string[]] $Arguments, [int] $Seconds = 15) {
    $start = [Diagnostics.ProcessStartInfo]::new((Get-Command wsb).Source)
    $Arguments | Where-Object { $_ } | ForEach-Object { $start.ArgumentList.Add($_) }
    $start.RedirectStandardOutput = $start.RedirectStandardError = $true
    $limit = (Get-Date).AddSeconds($Seconds)
    $run = [Diagnostics.Process]::Start($start)
    $said = $run.StandardOutput.ReadToEndAsync(), $run.StandardError.ReadToEndAsync()
    try {
        while (-not $run.WaitForExit(500)) {
            if ((Get-Date) -ge $limit) { return @{ Said = "wsb $($Arguments[0]) gave no answer in $Seconds seconds" } }
        }
    }
    finally {
        if (-not $run.HasExited) { $run.Kill() }
    }
    @{ Code = $run.ExitCode; Said = ($said | Where-Object { $_.Wait(2000) }).Result -join ' ' }
}

function Test-Closed([string] $sandbox) {
    $listed = Invoke-Wsb 'list'
    $listed.Code -eq 0 -and $listed.Said -notmatch $sandbox
}

function Stop-Sandbox([string] $sandbox) {
    $unanswered = $starting -eq $sandbox
    $patience = (Get-Date).AddSeconds($(if ($unanswered) { 30 } else { 6 }))
    while ($true) {
        if ((Invoke-Wsb 'stop', '--id', $sandbox).Code -eq 0) { return $true }
        $late = (Get-Date) -ge $patience
        if ($late -or -not $unanswered) {
            if (Test-Closed $sandbox) { return $true }
            if ($late) { return $false }
        }
        Start-Sleep -Seconds 1
    }
}

function Get-Clients {
    Get-Process WindowsSandbox* -ErrorAction SilentlyContinue | Where-Object Name -ne 'WindowsSandboxServer'
}

function Wait-NoSandbox {
    $closing = (Get-Date).AddSeconds(20)
    while ($true) {
        $listed = Invoke-Wsb 'list'
        $open = [regex]::Matches($listed.Said, $id) | ForEach-Object Value
        if ($listed.Code -eq 0 -and -not $open -and -not (Get-Clients)) { return }
        if ((Get-Date) -ge $closing) {
            if ($listed.Code -ne 0) { throw "can't tell whether a Sandbox is open: $($listed.Said)" }
            $own = $open | Where-Object { $_ -in (Get-Content -LiteralPath $running -ErrorAction SilentlyContinue) }
            if ($own) { throw "Windows Sandbox is still open after 20 seconds, and a run from this folder started it. If that run is over, close it: wsb stop --id $own" }
            throw 'Windows Sandbox is still open after 20 seconds, perhaps for someone else: run this again once it has closed'
        }
        Start-Sleep -Seconds 1
    }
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
    try {
        while (-not $run.WaitForExit(10000)) {
            if ((Get-Date) -ge $deadline) { return 'no answer in time' }
            if ($Meanwhile) { & $Meanwhile | Out-Null }
        }
    }
    finally {
        if (-not $run.HasExited) { $run.Kill($true) }
    }
    $run.ExitCode
}

function Use-Winapp {
    $code = Invoke-Winapp $args
    if ($code -ne 0) { throw "winapp $($args -join ' ') failed: $code" }
}

function Start-Sandbox([string[]] $options) {
    $script:sandbox = $script:starting = [guid]::NewGuid().ToString()
    $script:tried += $sandbox
    Add-Content -LiteralPath $running -Value $sandbox
    $answer = Invoke-Wsb (@('start', '--raw', '--id', $sandbox) + $options) 120
    if ($null -eq $answer.Code) { return $answer.Said }
    $script:starting = $null
    if ($answer.Code -ne 0) { "wsb could not start it: $($answer.Said)" }
}

function Open-Sandbox([string[]] $options, [switch] $Push) {
    foreach ($attempt in 1..2) {
        $failure = Start-Sandbox $options
        if (-not $failure -and $Push) {
            $env:WINAPP_EXPECT_SANDBOX = $sandbox
            $code = Invoke-Winapp 'target', 'push', 'sandbox', $staged, 'app'
            if ($code -ne 0) { $failure = "winapp could not copy the app: $code" }
        }
        if (-not $failure) { return }
        if ($attempt -eq 2 -or (Get-Date) -ge $deadline -or -not (Stop-Sandbox $sandbox)) { throw "no Sandbox to run the checks in: $failure" }
        Write-Warning "no Sandbox to run the checks in, trying once more: $failure"
        Wait-NoSandbox
    }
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
$sandbox = $starting = $null
$tried = @()
Remove-Item $running -ErrorAction SilentlyContinue
$deadline = (Get-Date).AddMinutes($Minutes)
Wait-NoSandbox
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
        Open-Sandbox '--config', $configuration
        Start-Process -FilePath wsb -ArgumentList 'connect', '--id', $sandbox -WindowStyle Hidden
        $missing = 0
        $done = Join-Path $Out 'done.txt'
        while (-not (Test-Path $done) -and (Get-Date) -lt $deadline) {
            Start-Sleep -Seconds 5
            $missing = if (Test-Closed $sandbox) { $missing + 1 } else { 0 }
            if ($missing -ge 3) { break }
        }
        if (Test-Path $done) {
            $closing = (Get-Date).AddMinutes(1)
            while (-not (Test-Closed $sandbox) -and (Get-Date) -lt $closing) {
                Start-Sleep -Seconds 5
            }
        }
        else {
            $exit = if ((Get-Date) -ge $deadline) { "no answer in $Minutes minutes" } else { 'the sandbox closed before the checks were done' }
        }
    }
    else {
        $inside = 'C:\WinApp\work'
        Open-Sandbox -Push
        Use-Winapp target push sandbox $PSScriptRoot guest
        Use-Winapp target exec sandbox '--' powershell.exe -NoProfile -Command "Remove-Item $inside\out -Recurse -Force -ErrorAction SilentlyContinue; Set-Culture en-US; exit 0"
        $pull = 'target', 'pull', 'sandbox', 'out', $Out
        $exit = Invoke-Winapp 'target', 'exec', 'sandbox', '--cwd', $inside, '--', 'powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$inside\guest\$Guest", '-App', "$inside\app", '-Out', "$inside\out" -Meanwhile { Invoke-Winapp $pull -Quiet }
        $deadline = (Get-Date).AddMinutes(2)
        $pulled = Invoke-Winapp $pull
        if ($pulled -ne 0) { $exit = "$(if ($exit -ne 0) { "$exit; " })winapp could not copy the last logs out: $pulled" }
    }
}
finally {
    Remove-Item Env:WINAPP_EXPECT_SANDBOX -ErrorAction SilentlyContinue
    $left = @($tried | Where-Object { -not (Stop-Sandbox $_) })
    if ($Window -and $sandbox) { Get-Clients | Where-Object CommandLine -match $sandbox | Stop-Process -Force -ErrorAction SilentlyContinue }
    if ($left) { $left | ForEach-Object { Write-Warning "sandbox $_ could not be stopped: wsb stop --id $_" } }
    else { Remove-Item $running -ErrorAction SilentlyContinue }
}

$wrong = $exit -ne 0
if ($wrong) { "the run ended early: $exit" }
$runs = @(Get-Content -LiteralPath (Join-Path $Out 'runs.txt') -ErrorAction SilentlyContinue)
if ($runs) { $runs } else { 'no check has ended' }
if (-not $runs -or $runs -cmatch ': (STOPPED|did not start|ended with (?!(0|-1)\b))|, [1-9]\d* wrong,|^the guest failed') { $wrong = $true }
foreach ($log in Get-ChildItem $Out -Filter 'check-*.txt') {
    "== $($log.Name)"
    $lines = @(Get-Content -LiteralPath $log.FullName | Select-String -Pattern 'WRONG|UNHANDLED|FAILED|ALL RIGHT|skipped' | ForEach-Object { $_.Line })
    $lines
    if ($lines -cmatch 'WRONG|UNHANDLED|FAILED') { $wrong = $true }
}
exit [int] $wrong
