use std::collections::{HashMap, HashSet};

use sysinfo::{ProcessesToUpdate, System};

#[derive(Clone, Debug)]
pub struct ProcEntry {
    pub pid: u32,
    pub name: String,
    pub exe: String,
    pub memory: u64,
    pub cpu: f32,
    pub start_time: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub by_name: HashMap<String, HashSet<u32>>,
    pub paths: Vec<String>,
    pub entries: Vec<ProcEntry>,
}

pub fn scan(system: &mut System) -> Snapshot {
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut snapshot = Snapshot::default();
    let own_pid = std::process::id();
    for (pid, process) in system.processes() {
        let pid = pid.as_u32();
        if pid == own_pid {
            continue;
        }
        let name = process.name().to_string_lossy().to_string();
        if name.trim().is_empty() {
            continue;
        }
        let exe = process
            .exe()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        snapshot
            .by_name
            .entry(name.to_lowercase())
            .or_default()
            .insert(pid);
        if !exe.is_empty() {
            snapshot.paths.push(exe.clone());
        }
        snapshot.entries.push(ProcEntry {
            pid,
            name,
            exe,
            memory: process.memory(),
            cpu: process.cpu_usage(),
            start_time: process.start_time(),
        });
    }
    snapshot
}

pub fn current_snapshot() -> Snapshot {
    let mut system = System::new();
    scan(&mut system)
}
