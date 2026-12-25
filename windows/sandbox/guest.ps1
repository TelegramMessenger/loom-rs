param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Out
)

$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
$runs = Join-Path $Out 'runs.txt'

$turnOn = Add-Type -PassThru -Namespace Guest -Name Animations -MemberDefinition @'
[DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")]
public static extern bool Set(uint action, uint wide, IntPtr value, uint flags);
'@
$turnOn::Set(0x1043, 0, [IntPtr] 1, 2) | Out-Null

foreach ($line in Get-Content -LiteralPath (Join-Path $App 'sandbox-checks.txt')) {
    if ($line -notmatch '^\s*(?:(?<beside>[\w-]+):\s+)?(?<check>\S.*?)\s*(?:\|\s*(?<seconds>\d+)\s*)?$') { continue }
    $folder = if ($Matches.beside) { Join-Path $App $Matches.beside } else { $App }
    $limit = if ($Matches.seconds) { [int] $Matches.seconds } else { 900 }
    $arguments = $Matches.check -split '\s+'
    $name = ("$($Matches.beside) $($Matches.check)" -replace '[^A-Za-z0-9]+', '-').Trim('-')
    $log = Join-Path $folder 'check.txt'
    $kept = Join-Path $Out "check-$name.txt"
    Remove-Item $log, (Join-Path $folder 'check-*.png') -ErrorAction SilentlyContinue

    $clock = [Diagnostics.Stopwatch]::StartNew()
    $run = $null
    $run = Start-Process -FilePath (Join-Path $folder 'LoomApp.exe') -ArgumentList $arguments -WorkingDirectory $folder -PassThru
    if (-not $run) {
        Add-Content -LiteralPath $runs -Value "${name}: did not start"
        continue
    }
    $run.Handle | Out-Null
    while (-not ($ended = $run.WaitForExit(2000)) -and $clock.Elapsed.TotalSeconds -lt $limit) {
        Copy-Item -LiteralPath $log -Destination $kept -Force -ErrorAction SilentlyContinue
    }
    $status = "ended with $($run.ExitCode)"
    if (-not $ended) {
        $run.Kill()
        $run.WaitForExit(10000) | Out-Null
        $status = "STOPPED at its limit of $limit s"
    }
    Copy-Item -LiteralPath $log -Destination $kept -Force -ErrorAction SilentlyContinue
    $pictures = @(Get-ChildItem $folder -Filter 'check-*.png')
    if ($pictures) {
        $pictures | Copy-Item -Destination (New-Item -ItemType Directory -Force (Join-Path $Out $name))
    }

    $lines = @(Get-Content -LiteralPath $kept -ErrorAction SilentlyContinue)
    $right = @($lines -match ' right: ').Count
    $wrong = @($lines -match ' WRONG: ').Count
    Add-Content -LiteralPath $runs -Value ('{0}: {1} after {2:0} s, {3} right, {4} wrong, {5} pictures, last line: {6}' -f $name, $status, $clock.Elapsed.TotalSeconds, $right, $wrong, $pictures.Count, $lines[-1])
}
