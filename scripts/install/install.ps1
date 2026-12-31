param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Sodashitsu\bin"),
    [string]$StateDir = (Join-Path $env:LOCALAPPDATA "Sodashitsu\state"),
    [switch]$NoPath
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$binSrc = Join-Path $scriptDir "bin"
if (-not (Test-Path $binSrc)) {
    throw "bin directory not found next to install.ps1"
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path $StateDir | Out-Null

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

Write-Host "Installed: $($installed -join ', ') -> $InstallDir"
Write-Host "State dir: $StateDir"
if ($installed -contains "soda.exe") {
    Write-Host ""
    Write-Host "Quick start (starts background server on 127.0.0.1:7780 + TUI):"
    Write-Host "  soda"
    Write-Host "  (or without reopening PowerShell: & `"$InstallDir\soda.exe`")"
}
