param(
    [string]$Target = "x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$CargoToml = Get-Content (Join-Path $Root "Cargo.toml") -Raw
$Version = [regex]::Match($CargoToml, '(?m)^version = "([^"]+)"$').Groups[1].Value
if ([string]::IsNullOrWhiteSpace($Version)) { throw "Could not read package version" }

$Binary = Join-Path $Root "target\$Target\release\ai-image-workbench.exe"
if (-not (Test-Path $Binary)) { throw "Missing release binary: $Binary" }

$BundleRoot = Join-Path $Root "target\$Target\release\bundle"
$PackageName = "Lumen-$Version-windows-x64"
$PackageDir = Join-Path $BundleRoot $PackageName
$Zip = Join-Path $BundleRoot "$PackageName.zip"

Remove-Item $PackageDir, $Zip -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $PackageDir | Out-Null
Copy-Item $Binary (Join-Path $PackageDir "Lumen.exe")
Copy-Item (Join-Path $Root "assets\lumen-logo.png") (Join-Path $PackageDir "lumen-logo.png")
Copy-Item (Join-Path $Root "README.md") (Join-Path $PackageDir "README.md")
Compress-Archive -Path $PackageDir -DestinationPath $Zip -CompressionLevel Optimal

Write-Output "Created $Zip"
