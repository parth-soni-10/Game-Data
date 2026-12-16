# Game Hours - per-user uninstaller
$ErrorActionPreference = 'SilentlyContinue'
$dest = Join-Path $env:LOCALAPPDATA 'GameHours'
$exe = Join-Path $dest 'gamehours.exe'

# Stop the running app and wait for it to exit so Windows releases the exe lock.
Get-Process gamehours -ErrorAction SilentlyContinue | ForEach-Object {
    Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
}
$deadline = (Get-Date).AddSeconds(5)
while ((Get-Process gamehours -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 100
}

# Remove only the program file. User data (key, sessions, config and posters)
# lives in the same folder, so keep it and remove the folder only when empty.
for ($i = 0; $i -lt 20; $i++) {
    if (-not (Test-Path $exe)) { break }
    Remove-Item -Force $exe -ErrorAction SilentlyContinue
    if (Test-Path $exe) { Start-Sleep -Milliseconds 200 }
}

Remove-Item -Force (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Game Hours.lnk')
Remove-Item -Force (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Game Hours.lnk')
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'GameHours'
if ((Test-Path $dest) -and -not (Get-ChildItem -Force $dest | Select-Object -First 1)) {
    Remove-Item -Force $dest
}

if (Test-Path $exe) {
    Write-Host "Game Hours could not remove $exe. Close the app and run this script again."
    exit 1
}
Write-Host 'Game Hours removed. Your data in %LOCALAPPDATA%\GameHours (or %APPDATA%\GameHours) is left in place.'
