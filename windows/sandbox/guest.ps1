$ErrorActionPreference = 'Continue'
$app = 'C:\Loom\app'
$out = 'C:\Loom\out'
$work = Join-Path $env:USERPROFILE 'loom'

try {
    Set-Culture en-US
    robocopy $app $work /MIR /NFL /NDL /NJH /NJS /NP | Out-Null
    foreach ($line in Get-Content -LiteralPath (Join-Path $app 'sandbox-checks.txt')) {
        if (-not $line.Trim()) { continue }
        $arguments = $line.Trim() -split '\s+'
        $name = ($arguments -join ' ') -replace '[^A-Za-z0-9]+', '-'
        $name = $name.Trim('-')
        Remove-Item (Join-Path $work 'check.txt'), (Join-Path $work 'check-*.png') -ErrorAction SilentlyContinue
        $run = Start-Process -FilePath (Join-Path $work 'LoomApp.exe') -ArgumentList $arguments -WorkingDirectory $work -PassThru
        $ended = $run.WaitForExit(15 * 60 * 1000)
        if (-not $ended) { $run.Kill() }
        $status = if ($ended) { $run.ExitCode } else { 'killed after 15 minutes' }
        Add-Content -LiteralPath (Join-Path $out 'runs.txt') -Value "$line ended with $status"
        if (Test-Path (Join-Path $work 'check.txt')) {
            Copy-Item (Join-Path $work 'check.txt') (Join-Path $out "check-$name.txt")
        }
        $pictures = Get-ChildItem $work -Filter 'check-*.png'
        if ($pictures) {
            $folder = New-Item -ItemType Directory -Force (Join-Path $out $name)
            $pictures | Copy-Item -Destination $folder
        }
    }
}
catch {
    Add-Content -LiteralPath (Join-Path $out 'runs.txt') -Value "the guest failed: $_"
}
finally {
    Set-Content -LiteralPath (Join-Path $out 'done.txt') -Value 'done'
    shutdown.exe /s /t 2
}
