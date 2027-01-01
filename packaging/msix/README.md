# Microsoft Store MSIX packaging

Game Hours is packaged as an x64 MSIX with full-trust desktop entry point.

## Microsoft requirements read for this package

- App package requirements for MSIX: https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements
  - MSIX is the recommended Store format; `.msix`, `.msixbundle` and `.msixupload` are accepted.
  - Store submissions do not need a CA-trusted certificate. The Store re-signs the package after certification.
  - The package version has four parts; for Windows 10/11 the fourth part is left as 0 when building.
  - The manifest identity values must match the app identity shown in Partner Center.
- How to distribute a Win32 app through Microsoft Store: https://learn.microsoft.com/en-us/windows/apps/distribute-through-store/how-to-distribute-your-win32-app-through-microsoft-store
  - Packaged MSIX apps get Store-managed updates; the OS checks updates about every 24 hours.
  - Unpackaged EXE/MSI apps keep their own updater and need a CA-trusted signature.
- Packaging overview: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/packaging
  - MSIX has package identity and replaces the installer.
  - Windows 10/11 desktop packages need a supported `TargetDeviceFamily` and `runFullTrust` for a classic desktop app.

## Build

From the repository root on Windows with Rust and the Windows SDK:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File packaging/msix/build-msix.ps1
```

The script runs `cargo build --release --locked`, creates the package assets from
`assets/icon-256.png`, packs with `makeappx.exe`, signs with a local
`CN=Game Hours` development certificate unless `-Unsigned` is passed, and
writes the `.msix.sha256` beside the package.

Local test output:

- `dist/microsoft-store/GameHours-2.26.0.0-x64.msix` (signed with the local development certificate)
- `dist/microsoft-store/GameHours-2.26.0.0-x64.msix.sha256`

Pass `-Unsigned` to build a local unsigned test copy named
`dist/microsoft-store/GameHours-2.26.0.0-x64-unsigned.msix` with its own .sha256
file. Per Microsoft's unsigned-package rule, that test manifest includes the
special `OID.2.25.311729368913984317654407730594956997722=1` publisher suffix,
so do not upload that test copy to the Store. Windows rejects unsigned packages
that contain executable activations (`0x80073D2B`), so this copy is not
installable and is only a manifest/packaging check. A locally signed package
needs machine-level trust for the development certificate before
`Add-AppxPackage` accepts it; the Store re-signs the normal signed package
after certification.

The default manifest identity (`GameHours` / `CN=Game Hours`) is for local
build and sideload testing only. Before Store submission, pass the exact
`-IdentityName` and `-Publisher` from Partner Center **View app identity
details** and rebuild. The Store replaces the local signature with its own.

## Store updates and user data

When the process has MSIX package identity, Game Hours reports
`Updates are managed by Microsoft Store.` and does not run the GitHub
self-updater or rollback. The Store updates the package.

The package EXE cannot write inside `WindowsApps`, so the app uses the real
user data folder. If `%LOCALAPPDATA%\GameHours` already has Game Hours data
(as with the portable installer), that existing folder is used; otherwise the
old `%APPDATA%\GameHours` fallback order is kept. Local-only behaviour and
privacy settings are unchanged.
