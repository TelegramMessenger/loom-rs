param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Out
)

$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
$runs = Join-Path $Out 'runs.txt'

foreach ($line in Get-Content -LiteralPath (Join-Path $App 'sandbox-checks.txt')) {
    if (-not $line.Trim()) { continue }
    $arguments = $line.Trim() -split '\s+'
    $name = (($arguments -join ' ') -replace '[^A-Za-z0-9]+', '-').Trim('-')
    Remove-Item (Join-Path $App 'check.txt'), (Join-Path $App 'check-*.png') -ErrorAction SilentlyContinue
    $run = Start-Process -FilePath (Join-Path $App 'LoomApp.exe') -ArgumentList $arguments -WorkingDirectory $App -PassThru
    $ended = $run.WaitForExit(15 * 60 * 1000)
    if (-not $ended) { $run.Kill() }
    $status = if ($ended) { $run.ExitCode } else { 'killed after 15 minutes' }
    Add-Content -LiteralPath $runs -Value "$line ended with $status"
    if (Test-Path (Join-Path $App 'check.txt')) {
        Copy-Item (Join-Path $App 'check.txt') (Join-Path $Out "check-$name.txt")
    }
    $pictures = Get-ChildItem $App -Filter 'check-*.png'
    if ($pictures) {
        $folder = New-Item -ItemType Directory -Force (Join-Path $Out $name)
        $pictures | Copy-Item -Destination $folder
    }
}
