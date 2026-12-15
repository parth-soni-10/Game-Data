# Game Hours - per-user uninstaller
$ErrorActionPreference = 'SilentlyContinue'
$dest = Join-Path $env:LOCALAPPDATA 'GameHours'
Get-Process gamehours -ErrorAction SilentlyContinue | Stop-Process -Force

Remove-Item -Recurse -Force $dest
Remove-Item -Force (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Game Hours.lnk')
Remove-Item -Force (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Game Hours.lnk')
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'GameHours'
Write-Host 'Game Hours removed (data in %APPDATA%\GameHours is left in place).'