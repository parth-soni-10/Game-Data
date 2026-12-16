# Installer

`install.ps1` is a per-user installer for the portable exe. It:

- copies `gamehours.exe` to `%LOCALAPPDATA%\GameHours`,
- creates Start Menu and Desktop shortcuts,
- optionally registers `HKCU\...\CurrentVersion\Run` with `-StartWithWindows`,
- launches the app unless `-NoLaunch` is passed.

`uninstall.ps1` stops the app, removes the installed exe, shortcuts and the
startup entry. Your data in `%LOCALAPPDATA%\GameHours` (or
`%APPDATA%\GameHours`) is left in place.

```powershell
.\install.ps1 -StartWithWindows
.\uninstall.ps1
```

A compiled MSI/MSIX installer is not produced yet.

## Code signing

Maintainers can sign releases by setting the repository secrets
`WINDOWS_CERT_PFX` (base64-encoded .pfx) and `WINDOWS_CERT_PASSWORD`. The
release workflow then signs `gamehours.exe` with SHA-256 + RFC 3161
timestamp and verifies the signature. Without the secrets, builds remain
unsigned (SmartScreen may warn).