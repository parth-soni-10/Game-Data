//! Published idle performance benchmark, measured by `scripts/benchmark-idle.ps1`.
//!
//! `web/data/performance.json` is the single source shared by this Settings
//! card, the README and the open-source page. The JSON comes from a real run
//! of the release executable, not from static guesses. Tests check that both
//! profiles stay inside the published budget and that the card text matches
//! the stored numbers.

use serde::Deserialize;

/// The benchmark result written by `scripts/benchmark-idle.ps1 -OutFile
/// web/data/performance.json`.
pub const PUBLISHED_JSON: &str = include_str!("../web/data/performance.json");

#[allow(dead_code)] // Deserialized published JSON; tests validate every field.
#[derive(Clone, Debug, Deserialize)]
pub struct Snapshot {
    pub schema: u32,
    pub measured_at: String,
    pub date: String,
    pub build: String,
    pub scenario: String,
    pub sample_seconds: u32,
    pub warmup_seconds: u32,
    pub budget_cpu_percent_one_core: f64,
    pub budget_working_set_mb: f64,
    pub within_budget: bool,
    pub profiles: Profiles,
    pub os: String,
    pub cpu: String,
    pub logical_cores: u32,
    pub ram_gb: f64,
    pub exe: String,
    pub exe_bytes: u64,
    pub exe_sha256: String,
    pub method: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Profiles {
    pub tray: Profile,
    pub low_memory_tray: Profile,
}

#[allow(dead_code)] // Deserialized published JSON; tests validate every field.
#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub cpu_percent_one_core: f64,
    pub cpu_percent_all_cores: f64,
    pub working_set_mb: f64,
    pub working_set_peak_mb: f64,
    pub private_mb: f64,
    pub private_peak_mb: f64,
    pub samples: u32,
}

pub fn published() -> Result<Snapshot, serde_json::Error> {
    serde_json::from_str(PUBLISHED_JSON)
}

/// Lines shown in Settings. Every number comes from the stored measurement.
pub fn summary_lines(snapshot: &Snapshot) -> Vec<String> {
    let cores = snapshot.logical_cores.max(1);
    let tray = &snapshot.profiles.tray;
    let low = &snapshot.profiles.low_memory_tray;
    vec![
        format!(
            "Release build, {} s sample after {} s warmup, measured {} on {} ({}, {} threads, {:.1} GB RAM).",
            snapshot.sample_seconds,
            snapshot.warmup_seconds,
            snapshot.date,
            snapshot.os,
            snapshot.cpu,
            snapshot.logical_cores,
            snapshot.ram_gb,
        ),
        format!(
            "Hidden tray: {:.2}% of one core ({:.3}% of {} threads), {:.1} MB working set.",
            tray.cpu_percent_one_core,
            tray.cpu_percent_all_cores,
            cores,
            tray.working_set_mb,
        ),
        format!(
            "Low-memory tray: {:.2}% of one core ({:.3}% of {} threads), {:.1} MB working set.",
            low.cpu_percent_one_core,
            low.cpu_percent_all_cores,
            cores,
            low.working_set_mb,
        ),
        format!(
            "Budget: {:.0}% of one logical core or less and {:.0} MB working set or less. Result: {}.",
            snapshot.budget_cpu_percent_one_core,
            snapshot.budget_working_set_mb,
            if snapshot.within_budget {
                "within budget"
            } else {
                "over budget"
            }
        ),
        format!(
            "Scenario: {}. Raw result: web/data/performance.json. Re-run: scripts/benchmark-idle.ps1.",
            snapshot.scenario
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_benchmark_parses_and_stays_inside_its_budget() {
        let snapshot = published().expect("published performance JSON parses");
        assert_eq!(snapshot.schema, 1);
        assert_eq!(snapshot.build, "release");
        assert!(snapshot.date.len() == 10 && snapshot.date.starts_with("20"));
        assert!(snapshot.measured_at.ends_with('Z'));
        assert!(snapshot.sample_seconds >= 5);
        assert!(snapshot.profiles.tray.samples == snapshot.sample_seconds);
        assert!(snapshot.profiles.low_memory_tray.samples == snapshot.sample_seconds);
        assert!(snapshot.logical_cores >= 1);
        assert!(snapshot.ram_gb > 0.0);
        assert!(snapshot.exe_bytes > 0);
        assert_eq!(snapshot.exe_sha256.len(), 64);
        assert!(snapshot.exe_sha256.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(snapshot.os.contains("Windows"));
        assert!(!snapshot.cpu.is_empty());
        assert!(snapshot.scenario.contains("tray"));
        assert!(snapshot.method.contains("TotalProcessorTime"));
        let cores = f64::from(snapshot.logical_cores);
        for (name, profile) in [
            ("tray", &snapshot.profiles.tray),
            ("low_memory_tray", &snapshot.profiles.low_memory_tray),
        ] {
            assert!(profile.cpu_percent_one_core >= 0.0, "{name} CPU");
            assert!(
                (profile.cpu_percent_all_cores - profile.cpu_percent_one_core / cores).abs()
                    < 0.002,
                "{name} all-core CPU must be one-core CPU divided by logical cores"
            );
            assert!(profile.working_set_mb > 0.0, "{name} working set");
            assert!(profile.working_set_peak_mb >= profile.working_set_mb);
            assert!(profile.private_mb > 0.0, "{name} private bytes");
            assert!(profile.private_peak_mb >= profile.private_mb);
            assert!(
                profile.cpu_percent_one_core <= snapshot.budget_cpu_percent_one_core,
                "{name} exceeds the published CPU budget"
            );
            assert!(
                profile.working_set_mb <= snapshot.budget_working_set_mb,
                "{name} exceeds the published memory budget"
            );
        }
        assert!(snapshot.within_budget);
        assert!(
            snapshot.profiles.low_memory_tray.cpu_percent_one_core
                <= snapshot.profiles.tray.cpu_percent_one_core,
            "low-memory tray should not use more CPU than the normal hidden tray"
        );
    }

    #[test]
    fn summary_lines_publish_the_stored_numbers() {
        let snapshot = published().unwrap();
        let text = summary_lines(&snapshot).join("\n");
        assert!(text.contains(&format!(
            "Release build, {} s sample after {} s warmup",
            snapshot.sample_seconds, snapshot.warmup_seconds
        )));
        assert!(text.contains(snapshot.date.as_str()));
        assert!(text.contains(&format!(
            "{:.2}% of one core",
            snapshot.profiles.tray.cpu_percent_one_core
        )));
        assert!(text.contains(&format!(
            "{:.1} MB working set",
            snapshot.profiles.tray.working_set_mb
        )));
        assert!(text.contains("Low-memory tray:"));
        assert!(text.contains(&format!(
            "{:.2}% of one core",
            snapshot.profiles.low_memory_tray.cpu_percent_one_core
        )));
        assert!(text.contains(&format!(
            "Budget: {:.0}% of one logical core or less and {:.0} MB working set or less. Result: within budget.",
            snapshot.budget_cpu_percent_one_core, snapshot.budget_working_set_mb
        )));
        assert!(text.contains("scripts/benchmark-idle.ps1"));
        assert!(text.contains("web/data/performance.json"));
    }
}
