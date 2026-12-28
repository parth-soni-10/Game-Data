# Measure Game Hours idle CPU and memory use from the real running app.
#
# Run with:
#   pwsh -File scripts/benchmark-idle.ps1
#   pwsh -File scripts/benchmark-idle.ps1 -OutFile web/data/performance.json
#
# Two idle profiles are measured from the real release executable: the normal
# hidden tray and the Low-memory tray mode. Each runs with an isolated
# GAMEHOURS_HOME and GAMEHOURS_BENCHMARK=1 so it can sit beside an installed
# copy without touching the real profile, tray shortcut, updates or disk scan.
# See src/main.rs for the benchmark hook.
param(
    [string]$Exe = "target/release/gamehours.exe",
    [ValidateRange(5, 3600)]
    [int]$Seconds = 30,
    [ValidateRange(0, 600)]
    [int]$WarmupSeconds = 10,
    [ValidateRange(0.01, 100)]
    [double]$BudgetCpuPercent = 10,
    [ValidateRange(1, 4096)]
    [double]$BudgetMemoryMb = 250,
    [string]$OutFile = ""
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Exe)) {
    $Exe = Join-Path $repoRoot $Exe
}
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    throw "Game Hours executable not found: $Exe. Build it with: cargo build --release --locked"
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path

function Measure-IdleProfile {
    param(
        [string]$Name,
        [string]$ConfigJson
    )
    $profileHome = Join-Path ([System.IO.Path]::GetTempPath()) ("gh-bench-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $profileHome -Force | Out-Null
    $oldHome = $env:GAMEHOURS_HOME
    $oldBench = $env:GAMEHOURS_BENCHMARK
    $proc = $null
    try {
        # Local-only profile, hidden in the tray on launch, so no sign-in key
        # is made and no game or sync work runs during the sample.
        [System.IO.File]::WriteAllText(
            (Join-Path $profileHome "config.json"),
            $ConfigJson,
            [System.Text.UTF8Encoding]::new($false)
        )
        $env:GAMEHOURS_HOME = $profileHome
        $env:GAMEHOURS_BENCHMARK = "1"
        $proc = Start-Process -FilePath $Exe -ArgumentList "--minimized" -PassThru
        $env:GAMEHOURS_HOME = $oldHome
        $env:GAMEHOURS_BENCHMARK = $oldBench
        $oldHome = $null
        $oldBench = $null

        try { $proc.WaitForInputIdle(10000) | Out-Null } catch { }
        Start-Sleep -Seconds $WarmupSeconds
        $proc.Refresh()
        if ($proc.HasExited) {
            $log = Join-Path $profileHome "logs\gamehours.log"
            $tail = if (Test-Path -LiteralPath $log) { (Get-Content -LiteralPath $log -Tail 8) -join "`n" } else { "no log" }
            throw "Game Hours exited before the $Name sample started (exit $($proc.ExitCode)). $tail"
        }

        $cpuStart = $proc.TotalProcessorTime.TotalSeconds
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        $workingSet = [System.Collections.Generic.List[double]]::new()
        $private = [System.Collections.Generic.List[double]]::new()
        for ($sample = 0; $sample -lt $Seconds; $sample += 1) {
            $proc.Refresh()
            if ($proc.HasExited) {
                throw "Game Hours exited during the $Name sample (exit $($proc.ExitCode))"
            }
            $workingSet.Add([double]$proc.WorkingSet64)
            $private.Add([double]$proc.PrivateMemorySize64)
            $remaining = $Seconds - $clock.Elapsed.TotalSeconds
            if ($remaining -gt 0) {
                $wait = [Math]::Min(1.0, $remaining)
                Start-Sleep -Milliseconds ([int]($wait * 1000))
            }
        }
        $clock.Stop()
        $proc.Refresh()
        if ($proc.HasExited) {
            throw "Game Hours exited at the end of the $Name sample (exit $($proc.ExitCode))"
        }
        $cpuSeconds = $proc.TotalProcessorTime.TotalSeconds - $cpuStart
        $elapsed = $clock.Elapsed.TotalSeconds
        $cpuOneCore = ($cpuSeconds / $elapsed) * 100.0
        $logical = [Math]::Max(1, [Environment]::ProcessorCount)
        $cpuAllCores = $cpuOneCore / $logical

        $wsAvg = ($workingSet | Measure-Object -Average).Average / 1MB
        $wsPeak = ($workingSet | Measure-Object -Maximum).Maximum / 1MB
        $privAvg = ($private | Measure-Object -Average).Average / 1MB
        $privPeak = ($private | Measure-Object -Maximum).Maximum / 1MB

        return [ordered]@{
            cpu_percent_one_core = [Math]::Round($cpuOneCore, 2)
            cpu_percent_all_cores = [Math]::Round($cpuAllCores, 3)
            working_set_mb = [Math]::Round($wsAvg, 1)
            working_set_peak_mb = [Math]::Round($wsPeak, 1)
            private_mb = [Math]::Round($privAvg, 1)
            private_peak_mb = [Math]::Round($privPeak, 1)
            samples = $workingSet.Count
        }
    } finally {
        if ($proc -and -not $proc.HasExited) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
        $env:GAMEHOURS_HOME = $oldHome
        $env:GAMEHOURS_BENCHMARK = $oldBench
        if (Test-Path -LiteralPath $profileHome) {
            Start-Sleep -Milliseconds 300
            Remove-Item -LiteralPath $profileHome -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

$tray = Measure-IdleProfile -Name "tray" -ConfigJson '{"local_only":true,"settings":["start_minimized"]}'
$lowMemory = Measure-IdleProfile -Name "low-memory tray" -ConfigJson '{"local_only":true,"low_memory_tray":true,"settings":["start_minimized"]}'

$os = Get-CimInstance Win32_OperatingSystem
$cpuInfo = Get-CimInstance Win32_Processor | Select-Object -First 1
$logical = [Math]::Max(1, [Environment]::ProcessorCount)
$ramGb = [Math]::Round($os.TotalVisibleMemorySize / 1MB, 1)
$exeHash = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash.ToLowerInvariant()
$exeBytes = (Get-Item -LiteralPath $Exe).Length
$now = [DateTimeOffset]::UtcNow
$within = $true
foreach ($profile in @($tray, $lowMemory)) {
    if ($profile.cpu_percent_one_core -gt $BudgetCpuPercent) { $within = $false }
    if ($profile.working_set_mb -gt $BudgetMemoryMb) { $within = $false }
}

$result = [ordered]@{
    schema = 1
    measured_at = $now.ToString("yyyy-MM-ddTHH:mm:ssZ")
    date = $now.ToString("yyyy-MM-dd")
    build = "release"
    scenario = "Hidden in the tray on a fresh local-only profile, no game running"
    sample_seconds = $Seconds
    warmup_seconds = $WarmupSeconds
    budget_cpu_percent_one_core = $BudgetCpuPercent
    budget_working_set_mb = $BudgetMemoryMb
    within_budget = $within
    profiles = [ordered]@{
        tray = $tray
        low_memory_tray = $lowMemory
    }
    os = "$($os.Caption) version $($os.Version) build $($os.BuildNumber)"
    cpu = "$($cpuInfo.Name)".Trim()
    logical_cores = $logical
    ram_gb = $ramGb
    exe = [System.IO.Path]::GetFileName($Exe)
    exe_bytes = $exeBytes
    exe_sha256 = $exeHash
    method = "Process TotalProcessorTime delta divided by wall time after warmup; WorkingSet64 and PrivateMemorySize64 sampled once per second; CPU is reported both as percentage of one logical core and across all logical cores."
}
$json = $result | ConvertTo-Json -Depth 5
if ($OutFile) {
    if (-not [System.IO.Path]::IsPathRooted($OutFile)) {
        $OutFile = Join-Path $repoRoot $OutFile
    }
    $parent = Split-Path -Parent $OutFile
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    [System.IO.File]::WriteAllText($OutFile, $json + "`n", [System.Text.UTF8Encoding]::new($false))
}
$json
