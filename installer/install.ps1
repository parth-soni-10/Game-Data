# Game Hours - per-user installer
param(
    [string]$Source = "$PSScriptRoot\gamehours.exe",
    [switch]$StartWithWindows,
    [switch]$NoLaunch
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Source)) {
    throw "gamehours.exe not found next to this script. Build it or pass -Source <path>."
}

$dest = Join-Path $env:LOCALAPPDATA 'GameHours'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
$exe = Join-Path $dest 'gamehours.exe'
Copy-Item -Force $Source $exe

$shell = New-Object -ComObject WScript.Shell
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
New-Item -ItemType Directory -Force -Path $startMenu | Out-Null
$shortcut = $shell.CreateShortcut((Join-Path $startMenu 'Game Hours.lnk'))
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $dest
$shortcut.Save()

$desktop = [Environment]::GetFolderPath('Desktop')
$desktopShortcut = $shell.CreateShortcut((Join-Path $desktop 'Game Hours.lnk'))
$desktopShortcut.TargetPath = $exe
$desktopShortcut.WorkingDirectory = $dest
$desktopShortcut.Save()

if ($StartWithWindows) {
    Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' `
        -Name 'GameHours' -Value "`"$exe`""
}

Write-Host "Installed Game Hours to $dest"
if (-not $NoLaunch) {
    Start-Process $exe
}