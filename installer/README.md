# Installer

`install.ps1` is a per-user installer for the portable exe. It:

- copies `gamehours.exe` to `%LOCALAPPDATA%\GameHours`,
- creates Start Menu and Desktop shortcuts,
- optionally registers `HKCU\...\CurrentVersion\Run` with `-StartWithWindows`,
- launches the app unless `-NoLaunch` is passed.

```powershell
.\install.ps1 -StartWithWindows
.\uninstall.ps1
```

A compiled MSI/MSIX installer is not produced yet. Code signing is wired
into the release workflow when the repository secrets `WINDOWS_CERT_PFX` and
`WINDOWS_CERT_PASSWORD` are configured.