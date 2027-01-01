# Build a local-test x64 MSIX for Game Hours.
# The package uses Microsoft Store updates: the packaged app detects package
# identity and does not run the GitHub self-updater.
param(
    [string]$Version = '',
    [string]$IdentityName = 'GameHours',
    [string]$Publisher = 'CN=Game Hours',
    [string]$PublisherDisplayName = 'Parth Soni',
    [string]$BuildNumber = '',
    [string]$OutputDir = '',
    [switch]$Unsigned,
    [string]$CertificateThumbprint = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

if (-not $Version) {
    $cargoLine = Select-String -Path (Join-Path $repoRoot 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $cargoLine) { throw 'Could not read the package version from Cargo.toml.' }
    $Version = $cargoLine.Matches.Groups[1].Value
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be three numbers from Cargo.toml (for example 2.26.0), got: $Version"
}
# Microsoft Store packages targeting Windows 10/11 leave the fourth version part as 0.
$packageVersion = "$Version.0"
if (-not $OutputDir) { $OutputDir = Join-Path $repoRoot 'dist\microsoft-store' }
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

Push-Location $repoRoot
try {
    $env:GAMEHOURS_BUILD_NUMBER = if ($BuildNumber.Trim()) { $BuildNumber.Trim() } else { $null }
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release --locked failed with exit code $LASTEXITCODE" }

    $exe = Join-Path $repoRoot 'target\release\gamehours.exe'
    if (-not (Test-Path $exe)) { throw "Release executable not found: $exe" }

    $stage = Join-Path $OutputDir 'stage'
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory -Force -Path (Join-Path $stage 'Assets') | Out-Null
    Copy-Item $exe (Join-Path $stage 'gamehours.exe')

    Add-Type -AssemblyName System.Drawing
    $icon = Join-Path $repoRoot 'assets\icon-256.png'
    function New-Logo([string]$Source, [string]$Destination, [int]$Size) {
        $image = [System.Drawing.Image]::FromFile($Source)
        try {
            $bitmap = New-Object System.Drawing.Bitmap $Size, $Size
            try {
                $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
                try {
                    $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                    $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                    $graphics.DrawImage($image, 0, 0, $Size, $Size)
                } finally { $graphics.Dispose() }
                $bitmap.Save($Destination, [System.Drawing.Imaging.ImageFormat]::Png)
            } finally { $bitmap.Dispose() }
        } finally { $image.Dispose() }
    }
    New-Logo $icon (Join-Path $stage 'Assets\StoreLogo.png') 50
    New-Logo $icon (Join-Path $stage 'Assets\Square44x44Logo.png') 44
    New-Logo $icon (Join-Path $stage 'Assets\Square150x150Logo.png') 150

    $manifest = Get-Content (Join-Path $PSScriptRoot 'AppxManifest.xml') -Raw
    $manifestPublisher = $Publisher
    if ($Unsigned) {
        # Microsoft requires this OID for local Add-AppxPackage -AllowUnsigned testing.
        $manifestPublisher = "$Publisher, OID.2.25.311729368913984317654407730594956997722=1"
    }
    $manifest = $manifest.Replace('{{IDENTITY_NAME}}', $IdentityName)
    $manifest = $manifest.Replace('{{PUBLISHER}}', $manifestPublisher)
    $manifest = $manifest.Replace('{{VERSION}}', $packageVersion)
    $manifest = $manifest.Replace('{{PUBLISHER_DISPLAY_NAME}}', $PublisherDisplayName)
    [IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest, [Text.UTF8Encoding]::new($false))

    $sdkBin = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $makeappx = Get-ChildItem -Path (Join-Path $sdkBin '10.*\x64\makeappx.exe') -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $makeappx) { throw "makeappx.exe not found under $sdkBin" }
    $suffix = if ($Unsigned) { '-unsigned' } else { '' }
    $msix = Join-Path $OutputDir "GameHours-$packageVersion-x64$suffix.msix"
    if (Test-Path $msix) { Remove-Item -Force $msix }
    & $makeappx.FullName pack /d $stage /p $msix /o
    if ($LASTEXITCODE -ne 0) { throw "makeappx failed with exit code $LASTEXITCODE" }

    if (-not $Unsigned) {
        $signtool = Get-ChildItem -Path (Join-Path $sdkBin '10.*\x64\signtool.exe') -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
        if (-not $signtool) { throw "signtool.exe not found under $sdkBin" }
        $cert = $null
        if ($CertificateThumbprint) {
            $cert = Get-Item "Cert:\CurrentUser\My\$CertificateThumbprint" -ErrorAction Stop
        } else {
            $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
                Where-Object { $_.Subject -eq $Publisher -and $_.NotAfter -gt (Get-Date) } |
                Sort-Object NotAfter -Descending | Select-Object -First 1
        }
        if (-not $cert) {
            $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $Publisher `
                -KeyAlgorithm RSA -KeyLength 2048 -HashAlgorithm SHA256 `
                -KeyUsage DigitalSignature -CertStoreLocation 'Cert:\CurrentUser\My' `
                -FriendlyName 'Game Hours MSIX local development signing' `
                -NotAfter (Get-Date).AddYears(3)
        }
        & $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $msix
        if ($LASTEXITCODE -ne 0) { throw "signtool sign failed with exit code $LASTEXITCODE" }
        $cerPath = Join-Path $OutputDir 'GameHours-Dev.cer'
        Export-Certificate -Cert $cert -FilePath $cerPath -Force | Out-Null
        Write-Host "Local development certificate: $($cert.Thumbprint)"
        Write-Host "Trust this certificate for local install testing: $cerPath"
    }

    $hash = (Get-FileHash $msix -Algorithm SHA256).Hash.ToLowerInvariant()
    $shaPath = "$msix.sha256"
    [IO.File]::WriteAllText($shaPath, "$hash  $([IO.Path]::GetFileName($msix))`n", [Text.Encoding]::ASCII)
    $file = Get-Item $msix
    $signature = Get-AuthenticodeSignature $msix
    Write-Host "MSIX: $($file.FullName)"
    Write-Host "Size: $($file.Length) bytes"
    Write-Host "SHA-256: $hash"
    Write-Host "Signature: $($signature.Status) - $($signature.StatusMessage)"
}
finally {
    Pop-Location
}
