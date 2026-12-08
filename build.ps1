# Builds dist\GameHours.exe — one file, no console window.
$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot

if (-not (Test-Path ".venv")) {
    py -3 -m venv .venv
}

$python = ".\.venv\Scripts\python.exe"
& $python -m pip install --upgrade pip
& $python -m pip install -r requirements.txt pyinstaller
if ($LASTEXITCODE -ne 0) { throw "dependency install failed" }

& $python tools\make_icon.py
if ($LASTEXITCODE -ne 0) { throw "icon generation failed" }

& $python -m PyInstaller --noconfirm --clean --onefile --windowed `
    --name GameHours `
    --icon assets\GameHours.ico `
    --hidden-import pystray._win32 `
    run_gamehours.py
if ($LASTEXITCODE -ne 0) { throw "PyInstaller build failed" }

Copy-Item -Force config.example.json dist\config.example.json
if (-not (Test-Path dist\games.json)) {
    Copy-Item games.json dist\games.json
}

Write-Host ""
Write-Host "Built dist\GameHours.exe"
Write-Host "Put config.json next to the exe (copy config.example.json and fill it in)."
