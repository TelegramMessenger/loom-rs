[CmdletBinding()]
param([Parameter(Mandatory)][string] $Destination, [string[]] $Only)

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

$x64 = 'x86_64-pc-windows-msvc'
$arm64 = 'aarch64-pc-windows-msvc'
$presenters = [ordered]@{
    'x64-windows'         = $x64, 'winui', @('--features', 'winui')
    'arm64-windows'       = $arm64, 'winui', @('--features', 'winui')
    'x64-windows\debug'   = $x64, 'debug', @('--features', 'winui,compiler')
    'arm64-windows\debug' = $arm64, 'debug', @('--features', 'winui,compiler')
}
$unknown = @($Only | Where-Object { $_ -and -not $presenters.Contains($_) })
if ($unknown) { throw "$($unknown -join ', ') isn't one of $($presenters.Keys -join ', ')." }
if ($Only -and -not $ours) { throw "-Only completes a package made before, and $Destination has none." }

if (Test-Path $made) { Remove-Item $made -Recurse -Force }
if ($Only) {
    Copy-Item $Destination $made -Recurse
    $earlier = (Get-Content (Join-Path $made 'VERSION') -Raw).Trim()
    foreach ($folder in $presenters.Keys) {
        $stale = Join-Path $made "$folder\STALE"
        if ($Only -contains $folder) { Remove-Item $stale -ErrorAction SilentlyContinue }
        elseif (-not (Test-Path $stale)) { Set-Content $stale $earlier }
    }
}
else {
    New-Item -ItemType Directory $made | Out-Null
}
$before = $env:RUSTFLAGS, $env:CARGO_PROFILE_RELEASE_DEBUG
$usual = $env:CARGO_PROFILE_RELEASE_LTO, $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS
$env:RUSTFLAGS = '-C target-feature=+crt-static'
$env:CARGO_PROFILE_RELEASE_DEBUG = 'line-tables-only'
Push-Location $root
try {
    foreach ($folder in $presenters.Keys) {
        if ($Only -and $Only -notcontains $folder) { continue }
        $triple, $output, $features = $presenters[$folder]
        $env:CARGO_PROFILE_RELEASE_LTO, $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = if ($output -eq 'winui') { 'thin', '1' } else { $usual }
        Copy-Presenter $triple "$target\$output" $features $folder
    }
    $env:CARGO_PROFILE_RELEASE_LTO, $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $usual

    Invoke-Tool cargo @('build', '--release', '-p', 'loom-compile', '--target', $x64, '--target-dir', "$target\tools")
    Copy-Item "$target\tools\$x64\release\loom-compile.exe" $made

    Invoke-Tool dotnet @('build', 'windows\generator\Loom.Generator.csproj', '-c', 'Release', '-o', "$target\generator", '-nologo', '-v', 'q')
    Copy-Item "$target\generator\Loom.Generator.dll" $made

    Copy-Item 'windows\generator\Loom.targets' $made
    if (Test-Path "$made\runtime") { Remove-Item "$made\runtime" -Recurse -Force }
    Copy-Item 'windows\presenter\app\Loom' "$made\runtime" -Recurse

    $commit = git rev-parse HEAD
    if (git status --porcelain) { $commit += ' with changes' }
    if ($Only) { $commit += ", only $($Only -join ', ')" }
    Set-Content "$made\VERSION" $commit
}
finally {
    Pop-Location
    $env:RUSTFLAGS, $env:CARGO_PROFILE_RELEASE_DEBUG = $before
    $env:CARGO_PROFILE_RELEASE_LTO, $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $usual
}

if (Test-Path $Destination) { Remove-Item $Destination -Recurse -Force }
Copy-Item $made $Destination -Recurse
Write-Host "Loom $commit is in $Destination"
