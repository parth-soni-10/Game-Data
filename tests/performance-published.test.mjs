// Published app performance benchmark checks.
// Run with: node --test tests/performance-published.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';

const root = new URL('../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root), 'utf8');
const raw = read('web/data/performance.json');
const data = JSON.parse(raw);
const html = read('web/open-source.html');
const readme = read('README.md');
const perfSource = read('src/perf.rs');
const settings = read('src/ui/settings.rs');
const main = read('src/main.rs');
const scriptPath = 'scripts/benchmark-idle.ps1';
const script = read(scriptPath);

const pct = (value, digits = 2) => value.toFixed(digits) + '%';
const mb = (value) => value.toFixed(1) + ' MB';

test('the published performance JSON is a real measured release run inside its budget', () => {
  assert.equal(data.schema, 1);
  assert.equal(data.build, 'release');
  assert.match(data.date, /^\d{4}-\d{2}-\d{2}$/);
  assert.match(data.measured_at, /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/);
  assert.equal(data.sample_seconds, 30);
  assert.equal(data.warmup_seconds, 10);
  assert.ok(data.budget_cpu_percent_one_core > 0 && data.budget_cpu_percent_one_core <= 100);
  assert.ok(data.budget_working_set_mb > 0);
  assert.equal(data.within_budget, true);
  assert.ok(data.logical_cores >= 1);
  assert.ok(data.ram_gb > 0);
  assert.ok(data.exe_bytes > 0);
  assert.match(data.exe_sha256, /^[0-9a-f]{64}$/);
  assert.match(data.os, /Windows/);
  assert.ok(data.cpu.length > 3);
  assert.match(data.scenario, /Hidden in the tray/);
  assert.match(data.method, /TotalProcessorTime/);
  assert.match(data.method, /WorkingSet64/);
  assert.match(data.method, /PrivateMemorySize64/);
  assert.doesNotMatch(raw, /C:\\\\Users|Parth/i, 'published JSON must not contain a local path or user name');
  for (const name of ['tray', 'low_memory_tray']) {
    const p = data.profiles[name];
    assert.ok(p, 'missing profile ' + name);
    assert.equal(p.samples, data.sample_seconds);
    assert.ok(p.cpu_percent_one_core >= 0, name + ' CPU');
    assert.ok(Math.abs(p.cpu_percent_all_cores - p.cpu_percent_one_core / data.logical_cores) < 0.002, name + ' all-core CPU matches one-core CPU divided by threads');
    assert.ok(p.working_set_mb > 0 && p.working_set_peak_mb >= p.working_set_mb, name + ' working set');
    assert.ok(p.private_mb > 0 && p.private_peak_mb >= p.private_mb, name + ' private bytes');
    assert.ok(p.cpu_percent_one_core <= data.budget_cpu_percent_one_core, name + ' stays inside CPU budget');
    assert.ok(p.working_set_mb <= data.budget_working_set_mb, name + ' stays inside memory budget');
  }
  assert.ok(data.profiles.low_memory_tray.cpu_percent_one_core <= data.profiles.tray.cpu_percent_one_core, 'low-memory tray uses no more CPU than the hidden tray');
});

test('the open-source page, README, app card and JSON publish the same measured numbers', () => {
  const tray = data.profiles.tray;
  const low = data.profiles.low_memory_tray;
  for (const [text, label] of [[html, 'open-source page'], [readme, 'README']]) {
    assert.ok(text.includes(pct(tray.cpu_percent_one_core)), label + ' tray CPU');
    assert.ok(text.includes(pct(tray.cpu_percent_all_cores, 3)), label + ' tray all-core CPU');
    assert.ok(text.includes(mb(tray.working_set_mb)), label + ' tray memory');
    assert.ok(text.includes(pct(low.cpu_percent_one_core)), label + ' low-memory CPU');
    assert.ok(text.includes(pct(low.cpu_percent_all_cores, 3)), label + ' low-memory all-core CPU');
    assert.ok(text.includes(mb(low.working_set_mb)), label + ' low-memory memory');
    assert.ok(text.includes('10% of one logical core'), label + ' CPU budget');
    assert.ok(text.includes('250 MB'), label + ' memory budget');
    assert.ok(text.includes('2026-12-28'), label + ' measured date');
    assert.ok(text.includes('12 logical cores'), label + ' logical core count');
    assert.ok(text.includes(scriptPath), label + ' benchmark command');
  }
  assert.match(html, /<h2 id="oss-performance-title">Measured performance budget<\/h2>/);
  assert.match(html, /href="\/data\/performance.json"/);
  assert.match(html, /Settings &rarr; Performance/);
  assert.match(html, /other PCs and Windows versions are not checked and may differ/);
  assert.match(html, /<caption class="sr-only">Published idle CPU and memory benchmark<\/caption>/);
  assert.match(perfSource, /include_str!\("\.\.\/web\/data\/performance\.json"\)/);
  assert.match(perfSource, /fn published\(\)/);
  assert.match(settings, /fn performance_card/);
  assert.match(settings, /card_heading\(ui, "chart-02", "Performance", Some\("Measured"\)\)/);
  assert.match(settings, /crate::perf::summary_lines/);
  assert.ok(main.includes('mod perf;'));
  assert.ok(main.includes('GAMEHOURS_BENCHMARK'));
});

test('the benchmark script measures the real release app in an isolated profile', () => {
  assert.ok(existsSync(new URL(scriptPath, root)), 'benchmark script exists');
  assert.match(script, /\$Exe = "target\/release\/gamehours\.exe"/);
  assert.match(script, /\$Seconds = 30/);
  assert.match(script, /\$WarmupSeconds = 10/);
  assert.match(script, /\$BudgetCpuPercent = 10\b/);
  assert.match(script, /\$BudgetMemoryMb = 250\b/);
  for (const token of [
    'GAMEHOURS_HOME',
    'GAMEHOURS_BENCHMARK',
    '--minimized',
    'low_memory_tray',
    'TotalProcessorTime',
    'WorkingSet64',
    'PrivateMemorySize64',
    'Stop-Process',
    'Remove-Item',
    'SHA256',
    'within_budget',
    'cpu_percent_one_core',
    'cpu_percent_all_cores',
    'working_set_mb',
  ]) {
    assert.ok(script.includes(token), 'benchmark script missing ' + token);
  }
  assert.match(main, /let benchmark = std::env::var_os\("GAMEHOURS_BENCHMARK"\)\.is_some\(\);/);
  assert.match(main, /if !benchmark \{[\s\S]{0,160}shared\.check_updates\(\);/);
  assert.match(main, /if !benchmark \{[\s\S]{0,120}shortcut::ensure_ready\(\);/);
});
