param([string]$Out)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$extension = Join-Path $PSScriptRoot 'vscode'
$about = Get-Content (Join-Path $extension 'package.json') -Raw | ConvertFrom-Json
if (-not $Out) { $Out = Join-Path $root "target\vscode\$($about.name)-$($about.version).vsix" }

cargo build --release -p loom-server --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE) { throw 'loom-server did not build' }

$manifest = @"
<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="$($about.name)" Version="$($about.version)" Publisher="$($about.publisher)" TargetPlatform="win32-x64" />
    <DisplayName>$($about.displayName)</DisplayName>
    <Description xml:space="preserve">$($about.description)</Description>
    <Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="$($about.engines.vscode)" /></Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code" /></Installation>
  <Dependencies />
  <Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" /></Assets>
</PackageManifest>
"@

$types = @"
<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json" />
  <Default Extension=".js" ContentType="application/javascript" />
  <Default Extension=".exe" ContentType="application/octet-stream" />
  <Default Extension=".vsixmanifest" ContentType="text/xml" />
</Types>
"@

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
if (Test-Path -LiteralPath $Out) { Remove-Item -LiteralPath $Out }
$package = [IO.Compression.ZipFile]::Open($Out, 'Create')
try {
    foreach ($part in @{ 'extension.vsixmanifest' = $manifest; '[Content_Types].xml' = $types }.GetEnumerator()) {
        $writer = [IO.StreamWriter]::new($package.CreateEntry($part.Key).Open())
        $writer.Write($part.Value)
        $writer.Dispose()
    }
    $files = @{ 'loom-server.exe' = Join-Path $root 'target\release\loom-server.exe' }
    foreach ($file in Get-ChildItem $extension -Recurse -File) {
        $files[$file.FullName.Substring($extension.Length + 1).Replace('\', '/')] = $file.FullName
    }
    foreach ($file in $files.GetEnumerator()) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($package, $file.Value, "extension/$($file.Key)") | Out-Null
    }
}
finally { $package.Dispose() }

"Made $Out"
