[CmdletBinding()]
param([Parameter(Mandatory)][string] $Destination)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$target = Join-Path $root 'target\package'
$made = Join-Path $target 'loom'
$Destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)

$ours = (Test-Path (Join-Path $Destination 'VERSION')) -and (Test-Path (Join-Path $Destination 'Loom.Generator.dll'))
if ((Test-Path $Destination) -and (Get-ChildItem $Destination) -and -not $ours) {
    throw "$Destination isn't empty, and isn't a folder this script made."
}

function Invoke-Tool([string] $Name, [string[]] $Arguments) {
    & $Name @Arguments
    if ($LASTEXITCODE) { throw "$Name $($Arguments -join ' ') failed." }
}

function Copy-Presenter([string] $Triple, [string] $Output, [string[]] $Features, [string] $Folder) {
    Invoke-Tool cargo (@('build', '--release', '-p', 'loom-presenter', '--target', $Triple, '--target-dir', $Output, '--no-default-features') + $Features)
    $path = (New-Item -ItemType Directory -Force (Join-Path $made $Folder)).FullName
    Copy-Item "$Output\$Triple\release\loom_presenter.dll", "$Output\$Triple\release\loom_presenter.pdb" $path
}

if (Test-Path $made) { Remove-Item $made -Recurse -Force }
New-Item -ItemType Directory $made | Out-Null

$x64 = 'x86_64-pc-windows-msvc'
$arm64 = 'aarch64-pc-windows-msvc'
$before = $env:RUSTFLAGS, $env:CARGO_PROFILE_RELEASE_DEBUG
$env:RUSTFLAGS = '-C target-feature=+crt-static'
$env:CARGO_PROFILE_RELEASE_DEBUG = 'line-tables-only'
Push-Location $root
try {
    Copy-Presenter $x64 "$target\uwp" @() 'x64-uwp'
    Copy-Presenter $x64 "$target\winui" @('--features', 'winui') 'x64-windows'
    Copy-Presenter $arm64 "$target\winui" @('--features', 'winui') 'arm64-windows'
    Copy-Presenter $x64 "$target\debug" @('--features', 'winui,compiler') 'x64-windows\debug'
    Copy-Presenter $arm64 "$target\debug" @('--features', 'winui,compiler') 'arm64-windows\debug'

    Invoke-Tool cargo @('build', '--release', '-p', 'loom-compile', '--target', $x64, '--target-dir', "$target\tools")
    Copy-Item "$target\tools\$x64\release\loom-compile.exe" $made

    Invoke-Tool dotnet @('build', 'windows\generator\Loom.Generator.csproj', '-c', 'Release', '-o', "$target\generator", '-nologo', '-v', 'q')
    Copy-Item "$target\generator\Loom.Generator.dll" $made

    Copy-Item 'windows\generator\Loom.targets' $made
    Copy-Item 'windows\presenter\app\Loom' "$made\runtime" -Recurse

    $commit = git rev-parse HEAD
    if (git status --porcelain) { $commit += ' with changes' }
    Set-Content "$made\VERSION" $commit
}
finally {
    Pop-Location
    $env:RUSTFLAGS, $env:CARGO_PROFILE_RELEASE_DEBUG = $before
}

if (Test-Path $Destination) { Remove-Item $Destination -Recurse -Force }
Copy-Item $made $Destination -Recurse
Write-Host "Loom $commit is in $Destination"
