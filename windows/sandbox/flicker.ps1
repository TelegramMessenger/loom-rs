param(
    [Parameter(Mandatory)] [string] $App,
    [Parameter(Mandatory)] [string] $Out
)

$ErrorActionPreference = 'Continue'
$out = $Out
$work = $App
New-Item -ItemType Directory -Force $out | Out-Null
$runs = Join-Path $out 'runs.txt'

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Screen
{
    [StructLayout(LayoutKind.Sequential)] public struct Box { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Box box);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[Screen]::SetProcessDPIAware() | Out-Null

function Get-Look([System.Drawing.Bitmap] $picture) {
    $colors = @{}
    $step = 24
    for ($y = 40; $y -lt $picture.Height; $y += $step) {
        for ($x = 4; $x -lt $picture.Width; $x += $step) {
            $colors[$picture.GetPixel($x, $y).ToArgb()] = $true
        }
    }
    $colors.Count
}

function Watch-Window([System.Diagnostics.Process] $run, [string] $name, [int] $seconds) {
    $run.Refresh()
    $window = $run.MainWindowHandle
    if ($window -eq [IntPtr]::Zero) {
        $titles = (Get-Process LoomApp -ErrorAction SilentlyContinue | ForEach-Object { "'$($_.MainWindowTitle)' $($_.MainWindowHandle)" }) -join ', '
        Add-Content $runs "${name}: no window, the app has $(if ($run.HasExited) { 'ended' } else { 'no main window' }); LoomApp: $titles"
        return
    }
    $box = New-Object Screen+Box
    [Screen]::GetWindowRect($window, [ref]$box) | Out-Null
    $width = $box.Right - $box.Left
    $height = $box.Bottom - $box.Top
    $looks = New-Object System.Collections.Generic.List[int]
    $kept = 0
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        $picture = New-Object System.Drawing.Bitmap $width, $height
        $graphics = [System.Drawing.Graphics]::FromImage($picture)
        $graphics.CopyFromScreen($box.Left, $box.Top, 0, 0, $picture.Size)
        $graphics.Dispose()
        $look = Get-Look $picture
        $looks.Add($look)
        if ($looks.Count -eq 1 -or ($look -le 3 -and $kept -lt 4)) {
            $picture.Save((Join-Path $out "$name-$($looks.Count).png"))
            if ($looks.Count -gt 1) { $kept++ }
        }
        $picture.Dispose()
        Start-Sleep -Milliseconds 50
    }
    $blank = ($looks | Where-Object { $_ -le 3 }).Count
    $most = ($looks | Measure-Object -Maximum).Maximum
    Set-Content (Join-Path $out "$name.txt") ($looks -join ' ')
    Add-Content $runs "${name}: $($looks.Count) pictures, $blank nearly empty, at most $most colors"
}

function Start-Reader([int] $seconds) {
    $tree = Join-Path $work 'tree\UiaTree.exe'
    Start-Job -ScriptBlock {
        param($tree, $seconds)
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $reads = 0
        while ($clock.Elapsed.TotalSeconds -lt $seconds) {
            & $tree Loom | Out-Null
            $reads++
        }
        $reads
    } -ArgumentList $tree, $seconds
}

function Test-Page([string] $build, [string] $page) {
    $name = $build + '-' + ($page -replace '[^A-Za-z0-9]+', '-').Trim('-')
    $run = Start-Process -FilePath (Join-Path $work "$build\LoomApp.exe") -ArgumentList $page -WorkingDirectory (Join-Path $work $build) -PassThru
    Start-Sleep -Seconds 6
    $run.Refresh()
    [Screen]::SetForegroundWindow($run.MainWindowHandle) | Out-Null
    Start-Sleep -Seconds 1
    Watch-Window $run "$name-still" 10
    $reader = Start-Reader 12
    Start-Sleep -Seconds 1
    Watch-Window $run "$name-read" 10
    $reads = Receive-Job $reader -Wait
    Add-Content $runs "${name}: the tree was read $reads times"
    $run.Kill()
    Start-Sleep -Seconds 2
}

function Test-Measure([string] $build, [string[]] $arguments) {
    $name = $build + (($arguments -join '-') -replace '[^A-Za-z0-9]+', '-')
    $folder = Join-Path $work $build
    $run = Start-Process -FilePath (Join-Path $folder 'LoomApp.exe') -ArgumentList $arguments -WorkingDirectory $folder -PassThru
    Start-Sleep -Seconds 3
    Watch-Window $run $name 10
    $run.WaitForExit(5 * 60 * 1000) | Out-Null
    if (-not $run.HasExited) { $run.Kill() }
    if (Test-Path (Join-Path $folder 'check.txt')) {
        Copy-Item (Join-Path $folder 'check.txt') (Join-Path $out "check-$name.txt")
    }
}

try {
    foreach ($build in 'base', 'new') {
        Test-Page $build 'Pages/trial.loom'
        Test-Page $build 'Pages/controls.loom'
    }
    foreach ($build in 'new', 'base') {
        Test-Measure $build '--measure', 'loom'
        Test-Measure $build '--measure', 'loom', 'reader'
    }
}
catch {
    Add-Content $runs "the guest failed: $_"
}
finally {
    Get-Process LoomApp -ErrorAction SilentlyContinue | Stop-Process -Force
}
