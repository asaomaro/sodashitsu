param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Sodashitsu\bin"),
    [string]$StateDir = (Join-Path $env:LOCALAPPDATA "Sodashitsu\state"),
    [switch]$NoPath,
    [switch]$NoShortcuts,
    [switch]$DesktopShortcuts
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$binSrc = Join-Path $scriptDir "bin"
if (-not (Test-Path $binSrc)) {
    throw "bin directory not found next to install.ps1"
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path $StateDir | Out-Null

# Stop running local binaries if present so overwrite succeeds cleanly.
foreach ($procName in @("soda-desktop-assistant-win", "soda-desktop-webview", "soda")) {
    Get-Process -Name $procName -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 300

$installed = @()
Get-ChildItem -Path $binSrc -Filter "*.exe" -File | ForEach-Object {
    $dst = Join-Path $InstallDir $_.Name
    Copy-Item -Force -Path $_.FullName -Destination $dst
    $installed += $_.Name
}

if ($installed.Count -eq 0) {
    throw "No .exe files found in $binSrc"
}

if (-not $NoPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if ($userPath) {
        $parts = $userPath -split ';' | Where-Object { $_ -and $_.Trim() -ne '' }
    }
    $already = $parts | Where-Object { $_.TrimEnd('\') -ieq $InstallDir.TrimEnd('\') }
    if (-not $already) {
        $newPath = (($parts + $InstallDir) -join ';')
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Write-Host "Added to User PATH: $InstallDir (reopen PowerShell to apply)"
    }
}

function New-SodaShortcut {
    param(
        [string]$ShortcutPath,
        [string]$TargetExe,
        [string]$Arguments,
        [string]$Description,
        [int]$WindowStyle = 1
    )
    $wsh = New-Object -ComObject WScript.Shell
    $sc = $wsh.CreateShortcut($ShortcutPath)
    $sc.TargetPath = $TargetExe
    $sc.Arguments = $Arguments
    $sc.WorkingDirectory = $env:USERPROFILE
    $sc.IconLocation = "$TargetExe,0"
    $sc.Description = $Description
    $sc.WindowStyle = $WindowStyle
    $sc.Save()
}

$sodaExe = Join-Path $InstallDir "soda.exe"
if (-not $NoShortcuts -and (Test-Path $sodaExe)) {
    $startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Sodashitsu"
    New-Item -ItemType Directory -Force -Path $startMenuDir | Out-Null
    New-SodaShortcut -ShortcutPath (Join-Path $startMenuDir "Sodashitsu.lnk") `
        -TargetExe $sodaExe -Arguments "--gui" -Description "Sodashitsu (Win32 WebView)" -WindowStyle 7
    New-SodaShortcut -ShortcutPath (Join-Path $startMenuDir "Sodashitsu (TUI).lnk") `
        -TargetExe $sodaExe -Arguments "--tui" -Description "Sodashitsu (Terminal UI)" -WindowStyle 1
    Write-Host "Created Start Menu shortcuts: $startMenuDir"

    if ($DesktopShortcuts) {
        $desktopDir = [Environment]::GetFolderPath("Desktop")
        New-SodaShortcut -ShortcutPath (Join-Path $desktopDir "Sodashitsu.lnk") `
            -TargetExe $sodaExe -Arguments "--gui" -Description "Sodashitsu (Win32 WebView)" -WindowStyle 7
        New-SodaShortcut -ShortcutPath (Join-Path $desktopDir "Sodashitsu (TUI).lnk") `
            -TargetExe $sodaExe -Arguments "--tui" -Description "Sodashitsu (Terminal UI)" -WindowStyle 1
        Write-Host "Created Desktop shortcuts: $desktopDir"
    }
}

Write-Host "Installed: $($installed -join ', ') -> $InstallDir"
Write-Host "State dir: $StateDir"
if ($installed -contains "soda.exe") {
    Write-Host ""
    Write-Host "Quick start:"
    Write-Host "  soda         # Start/reuse background server on 127.0.0.1:7780 (prints initial token on first run)"
    Write-Host "  soda --gui   # Open Win32 WebView app (same as double-clicking soda.exe)"
    Write-Host "  soda --tui   # Open Terminal UI"
    Write-Host "  soda token   # Issue a one-time login code (OTP)"
    Write-Host "  soda kill    # Stop the background server"
}
