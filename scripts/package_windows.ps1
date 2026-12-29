param(
    [string]$Target = "x86_64-pc-windows-msvc"
)

$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$CargoToml = (Get-Content (Join-Path $Root "Cargo.toml") -Raw) -replace "`r", ""
$Version = [regex]::Match($CargoToml, '(?m)^version = "([^"]+)"$').Groups[1].Value
if ([string]::IsNullOrWhiteSpace($Version)) { throw "Could not read package version from Cargo.toml" }

$Binary = Join-Path $Root "target\$Target\release\ai-image-workbench.exe"
if (-not (Test-Path $Binary)) { throw "Missing release binary: $Binary" }

$BundleRoot = Join-Path $Root "target\$Target\release\bundle"
$WorkDir = Join-Path $BundleRoot "win-work"
$StageDir = Join-Path $WorkDir "Lumen"
$Zip = Join-Path $BundleRoot "Lumen-$Version-windows-x64-portable.zip"
$SetupExe = Join-Path $BundleRoot "Lumen-$Version-windows-x64-setup.exe"
$IcoPath = Join-Path $WorkDir "Lumen.ico"

Remove-Item $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item $Zip, $SetupExe, $IcoPath -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $StageDir -Force | Out-Null

Copy-Item $Binary (Join-Path $StageDir "Lumen.exe")
Copy-Item (Join-Path $Root "assets\lumen-logo.png") (Join-Path $StageDir "lumen-logo.png")
if (Test-Path (Join-Path $Root "LICENSE")) {
    Copy-Item (Join-Path $Root "LICENSE") (Join-Path $StageDir "LICENSE")
}
Copy-Item (Join-Path $Root "README.md") (Join-Path $StageDir "README.md")

# Build a 256x256 PNG and wrap it into a Windows .ico file.
$PythonCmd = Get-Command python -ErrorAction SilentlyContinue
if (-not $PythonCmd) { $PythonCmd = Get-Command python3 -ErrorAction SilentlyContinue }
if (-not $PythonCmd) { throw "python is required to generate Lumen.ico" }
$Python = $PythonCmd.Source
$Png256 = Join-Path $WorkDir "logo-256.png"
$LogoSrc = Join-Path $Root "assets\lumen-logo.png"
$magick = Get-Command magick -ErrorAction SilentlyContinue
if ($magick) {
    & $magick.Source $LogoSrc -resize 256x256 $Png256
    if ($LASTEXITCODE -ne 0) { throw "magick resize failed" }
} else {
    try { Add-Type -AssemblyName System.Drawing.Common -ErrorAction Stop } catch { Add-Type -AssemblyName System.Drawing }
    $SourceImage = [System.Drawing.Image]::FromFile($LogoSrc)
    $Bitmap = New-Object System.Drawing.Bitmap 256, 256
    $Graphics = [System.Drawing.Graphics]::FromImage($Bitmap)
    try {
        $Graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $Graphics.DrawImage($SourceImage, 0, 0, 256, 256)
        $Bitmap.Save($Png256, [System.Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $Graphics.Dispose()
        $Bitmap.Dispose()
        $SourceImage.Dispose()
    }
}
& $Python (Join-Path $Root "scripts\png_to_ico.py") $Png256 $IcoPath
if ($LASTEXITCODE -ne 0) { throw "png_to_ico.py failed with exit code $LASTEXITCODE" }
Copy-Item $IcoPath (Join-Path $StageDir "Lumen.ico")

# Portable ZIP (no lumen-installation marker -> updater only notifies and opens release page).
Compress-Archive -Path $StageDir -DestinationPath $Zip -CompressionLevel Optimal
Write-Output "Created $Zip"

# Per-user NSIS installer (writes lumen-installation marker -> in-app silent update supported).
$Makensis = $null
$cmd = Get-Command makensis -ErrorAction SilentlyContinue
if ($cmd) { $Makensis = $cmd.Source }
if (-not $Makensis) {
    foreach ($candidate in @(
        "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
        "$env:ProgramFiles\NSIS\makensis.exe"
    )) {
        if ($candidate -and (Test-Path $candidate)) { $Makensis = $candidate; break }
    }
}
if ($Makensis) {
    $NsiScript = Join-Path $Root "scripts\installer\lumen.nsi"
    & $Makensis "/DVERSION=$Version" "/DSRC_DIR=$StageDir" "/DOUT_FILE=$SetupExe" $NsiScript
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $SetupExe)) {
        throw "makensis failed to build $SetupExe (exit $LASTEXITCODE)"
    }
    Write-Output "Created $SetupExe"
} else {
    if ($env:REQUIRE_INSTALLER -eq "1") {
        throw "makensis (NSIS) is required to build the Windows installer on release builds"
    }
    Write-Warning "NSIS makensis not found; skipped Windows setup.exe (portable zip still created)"
}
