//! Live system readings, including JARVIS's own full process tree (WebView2 included).
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};
use sysinfo::{Disks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Serialize, Clone, Debug)]
pub struct Drive {
    pub name: String,
    pub free: u64,
    pub total: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Battery {
    pub percent: u8,
    pub plugged_in: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Snapshot {
    /// None until two readings exist to compare.
    pub cpu_percent: Option<f32>,
    /// Load of each processor thread, once two readings exist.
    pub cores: Vec<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    pub drives: Vec<Drive>,
    pub battery: Option<Battery>,
    pub jarvis_memory: u64,
    pub jarvis_processes: usize,
}

pub struct Monitor(Mutex<(System, bool)>);

impl Monitor {
    pub fn new() -> Result<Monitor, String> {
        let system = System::new().map_err(|e| format!("Windows would not share system readings: {e}"))?;
        Ok(Monitor(Mutex::new((system, false))))
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (sys, primed) = &mut *guard;
        sys.refresh_memory();
        sys.refresh_cpu_usage();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory());

        let all: Vec<_> = sys.processes().values().map(|p| (p.pid(), p.parent(), p.start_time())).collect();
        let tree = family(Pid::from_u32(std::process::id()), &all);
        let snapshot = Snapshot {
            cpu_percent: primed.then(|| sys.global_cpu_usage()),
            cores: if *primed { sys.cpus().iter().map(|c| c.usage()).collect() } else { vec![] },
            memory_used: sys.used_memory(),
            memory_total: sys.total_memory(),
            // If Windows won't list the drives, they are left out rather than guessed.
            drives: Disks::new_with_refreshed_list()
                .iter()
                .flat_map(|disks| disks.iter())
                .filter(|d| d.total_space() > 0 && !d.is_removable())
                .map(|d| Drive {
                    name: d.mount_point().display().to_string(),
                    free: d.available_space(),
                    total: d.total_space(),
                })
                .collect(),
            battery: battery(),
            jarvis_memory: tree.iter().filter_map(|p| sys.process(*p)).map(|p| p.memory()).sum(),
            jarvis_processes: tree.len(),
        };
        *primed = true;
        snapshot
    }

    /// The programs using the most memory, their processes added together, as (name, bytes).
    pub fn heaviest(&self, count: usize) -> Vec<(String, u64)> {
        let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut sums: HashMap<String, u64> = HashMap::new();
        for p in guard.0.processes().values() {
            *sums.entry(p.name().to_string_lossy().trim_end_matches(".exe").to_string()).or_default() += p.memory();
        }
        let mut all: Vec<_> = sums.into_iter().collect();
        all.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        all.truncate(count);
        all
    }

    pub fn running(&self, exe: &str) -> Option<u32> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let sys = &mut guard.0;
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let found = sys.processes().values().find(|p| p.name().eq_ignore_ascii_case(exe));
        found.map(|p| p.pid().as_u32())
    }
}

/// A process and everything it started, from (process, parent, start time). Windows reuses process numbers, so
/// a "child" older than its parent really belonged to an earlier program with the same number.
fn family(root: Pid, all: &[(Pid, Option<Pid>, u64)]) -> HashSet<Pid> {
    let started: HashMap<Pid, u64> = all.iter().map(|(pid, _, at)| (*pid, *at)).collect();
    let mut tree = HashSet::from([root]);
    loop {
        let before = tree.len();
        for (pid, parent, at) in all {
            if parent.is_some_and(|p| tree.contains(&p) && started.get(&p).is_some_and(|began| at >= began)) {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            return tree;
        }
    }
}

fn battery() -> Option<Battery> {
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // 255 means unknown; flag 128 means the PC has no battery.
    let ok = unsafe { GetSystemPowerStatus(&mut s) } != 0;
    (ok && s.BatteryLifePercent <= 100 && s.BatteryFlag & 128 == 0)
        .then_some(Battery { percent: s.BatteryLifePercent, plugged_in: s.ACLineStatus == 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_its_own_descendants() {
        let p = Pid::from_u32;
        // 20 and 21 are ours. 30 was started by an older program that also had number 10.
        let all = [(p(10), Some(p(1)), 100), (p(21), Some(p(20)), 102), (p(20), Some(p(10)), 101), (p(30), Some(p(10)), 50), (p(31), Some(p(30)), 120)];
        assert_eq!(family(p(10), &all), HashSet::from([p(10), p(20), p(21)]));
    }
}
