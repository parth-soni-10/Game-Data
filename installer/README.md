# Installer

`install.ps1` is a per-user installer for the portable exe. It:

- finds the source exe: `-Source`, `gamehours-windows-x64.exe` or
  `gamehours.exe` next to the script (the release zip layout), then
  `..\target\release\gamehours.exe` in a source checkout,
- stops a running `gamehours` process and waits up to 5 seconds for it to exit,
- copies the exe to `%LOCALAPPDATA%\GameHours\gamehours.exe`,
- creates Start Menu and Desktop shortcuts,
- optionally registers `HKCU\...\CurrentVersion\Run` with `-StartWithWindows`,
- launches the app unless `-NoLaunch` is passed.

`uninstall.ps1` stops the app, removes the installed exe, shortcuts and the
startup entry. Your data in `%LOCALAPPDATA%\GameHours` (or
`%APPDATA%\GameHours`) is left in place.

Extract `gamehours-windows-x64.zip` and run:

```powershell
.\install.ps1 -StartWithWindows
.\uninstall.ps1
```

From the repository root after `cargo build --release`, run
`.\installer\install.ps1 -StartWithWindows` or pass `-Source <path>`.

`uninstall.ps1` stops the app before removing the installed exe.

An x64 MSIX package can be built with `packaging/msix/build-msix.ps1`.
See `packaging/msix/README.md` for the Store identity values that must be
replaced before Partner Center submission.

## Code signing

Maintainers can sign releases by setting the repository secrets
`WINDOWS_CERT_PFX` (base64-encoded .pfx) and `WINDOWS_CERT_PASSWORD`. The
release workflow then signs `gamehours.exe` with SHA-256 + RFC 3161
timestamp and verifies the signature. Without the secrets, builds remain
unsigned (SmartScreen may warn).