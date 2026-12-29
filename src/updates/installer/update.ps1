# Runs outside Lumen so Windows can replace Lumen.exe after the app exits.
# Passed via `powershell.exe -NoProfile -NonInteractive -Command`; parameters arrive in LUMEN_UPDATE_* env vars.
$ErrorActionPreference = 'Stop'
$ParentId = [int]$env:LUMEN_UPDATE_PARENT
$Setup = $env:LUMEN_UPDATE_SETUP
$Executable = $env:LUMEN_UPDATE_EXE
$Relaunch = $env:LUMEN_UPDATE_RELAUNCH
$Expected = $env:LUMEN_UPDATE_SHA256
$held = $null

function Get-Sha256([IO.Stream]$stream) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { -join ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') }) }
    finally { $sha.Dispose() }
}

function Wait-Unlocked([string]$directory, [string]$exe, [int]$timeoutSeconds = 10) {
    $deadline = [DateTime]::UtcNow.AddSeconds($timeoutSeconds)
    $prefix = [IO.Path]::GetFullPath($directory).TrimEnd([char]92) + [char]92
    while ([DateTime]::UtcNow -lt $deadline) {
        $alive = @(Get-Process -Name Lumen -ErrorAction SilentlyContinue | Where-Object {
            $_.Path -and $_.Path.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)
        })
        if ($alive.Count -eq 0) { break }
        Start-Sleep -Milliseconds 200
    }
    while ([DateTime]::UtcNow -lt $deadline) {
        try {
            $probe = [IO.File]::Open($exe, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            $probe.Dispose()
            return
        } catch [UnauthorizedAccessException] {
            return
        } catch {
            Start-Sleep -Milliseconds 200
        }
    }
}

$Log = if ($Setup) { Join-Path (Split-Path -Parent $Setup) 'install-error.log' } else { $null }
try {
    # Do not leak updater variables into the relaunched GUI app or its installer.
    Remove-Item -Path Env:LUMEN_UPDATE_* -ErrorAction SilentlyContinue
    $parent = Get-Process -Id $ParentId -ErrorAction SilentlyContinue
    if ($parent) { $parent.WaitForExit() }
    if (-not $Executable -or -not (Test-Path -LiteralPath $Executable)) {
        throw 'Lumen.exe location is invalid'
    }
    $directory = Split-Path -Parent $Executable
    Wait-Unlocked $directory $Executable 10

    # Open the verified installer without write/delete sharing and keep it held until installation finishes.
    $held = [IO.File]::Open($Setup, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    if (-not $Expected -or (Get-Sha256 $held) -ne $Expected) {
        throw 'the update package changed after signature verification'
    }
    $before = (Get-FileHash -LiteralPath $Executable -Algorithm SHA256).Hash

    # NSIS requires /D to be last and unquoted; it consumes the remainder of the command line.
    $process = Start-Process -FilePath $Setup -ArgumentList "/S /D=$directory" -Wait -PassThru
    if ($process.ExitCode -notin @(0, 1641, 3010)) { throw "NSIS installer failed with exit code $($process.ExitCode)" }

    $after = (Get-FileHash -LiteralPath $Executable -Algorithm SHA256).Hash
    if ($process.ExitCode -in @(1641, 3010)) {
        throw "installer requires a Windows restart (exit $($process.ExitCode))"
    }
    if ($after -eq $before) {
        throw 'the installer left the application unchanged'
    }

    $held.Dispose()
    $held = $null
    if ($Log -and (Test-Path -LiteralPath $Log)) { Remove-Item -LiteralPath $Log -Force -ErrorAction SilentlyContinue }
    if (Test-Path -LiteralPath $Setup) { Remove-Item -LiteralPath $Setup -Force -ErrorAction SilentlyContinue }
    if ($Relaunch -eq '1') { Start-Process -FilePath $Executable -WorkingDirectory $directory }
    exit 0
} catch {
    if ($held) { $held.Dispose(); $held = $null }
    if ($Setup -and (Test-Path -LiteralPath $Setup)) { Remove-Item -LiteralPath $Setup -Force -ErrorAction SilentlyContinue }
    if ($Log) {
        try {
            $summary = if ($_.Exception -and $_.Exception.Message) { $_.Exception.Message.Trim() } else { ($_ | Out-String).Trim() }
            $detail = $_ | Out-String
            "$summary`r`n$detail" | Set-Content -Path $Log -Encoding UTF8 -ErrorAction Stop
        } catch {
            Write-Error "could not write $Log" -ErrorAction Continue
        }
    }
    # Restore the user's running app (still the previous version) when they asked to restart.
    if ($Relaunch -eq '1' -and $Executable -and (Test-Path -LiteralPath $Executable)) {
        try { Start-Process -FilePath $Executable -WorkingDirectory (Split-Path -Parent $Executable) }
        catch { Write-Error 'could not restart the application' -ErrorAction Continue }
    }
    exit 1
}
