param(
    [Parameter(Mandatory)] [string] $Guest
)

$ErrorActionPreference = 'Continue'
$out = 'C:\Loom\out'
$app = Join-Path $env:USERPROFILE 'loom'
try {
    Set-Culture en-US
    robocopy 'C:\Loom\app' $app /MIR /NFL /NDL /NJH /NJS /NP | Out-Null
    & (Join-Path $PSScriptRoot $Guest) -App $app -Out $out
}
catch {
    Add-Content -LiteralPath (Join-Path $out 'runs.txt') -Value "the guest failed: $_"
}
finally {
    Set-Content -LiteralPath (Join-Path $out 'done.txt') -Value 'done'
    shutdown.exe /s /t 2
}
