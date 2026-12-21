# Game Hours - per-user installer
param(
    [string]$Source = '',
    [switch]$StartWithWindows,
    [switch]$NoLaunch
)

$ErrorActionPreference = 'Stop'
if (-not $Source) {
    $candidates = @(
        (Join-Path $PSScriptRoot 'gamehours-windows-x64.exe'),
        (Join-Path $PSScriptRoot 'gamehours.exe'),
        (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\gamehours.exe')
    )
    $Source = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Source -or -not (Test-Path $Source)) {
    throw "gamehours-windows-x64.exe not found next to this script. Build it or pass -Source <path>."
}

$dest = Join-Path $env:LOCALAPPDATA 'GameHours'
New-Item -ItemType Directory -Force -Path $dest | Out-Null
$exe = Join-Path $dest 'gamehours.exe'

# Stop a running copy and wait for it to exit so Windows releases the exe lock.
Get-Process gamehours -ErrorAction SilentlyContinue | ForEach-Object {
    Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
}
$deadline = (Get-Date).AddSeconds(5)
while ((Get-Process gamehours -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 100
}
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
        -Name 'GameHours' -Value "`"$exe`" --minimized"
}

Write-Host "Installed Game Hours to $dest"
if (-not $NoLaunch) {
    Start-Process $exe
}