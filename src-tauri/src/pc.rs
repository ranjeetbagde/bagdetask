use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Serialize, Clone)]
pub struct ProcInfo { pub name: String, pub mb: u64, pub count: u32, pub pid: u32 }
#[derive(Serialize, Clone)]
pub struct Fix { pub label: String, pub action: String, pub pid: Option<u32>, pub name: Option<String> }
#[derive(Serialize, Clone)]
pub struct Issue { pub id: String, pub severity: String, pub title: String, pub detail: String, pub fix: Option<Fix> }
#[derive(Serialize)]
pub struct Disk { #[serde(rename = "totalGB")] pub total_gb: f64, #[serde(rename = "freeGB")] pub free_gb: f64, #[serde(rename = "usedPct")] pub used_pct: u32 }
#[derive(Serialize)]
pub struct Temp { pub mb: u64, pub files: u64 }
#[derive(Serialize)]
pub struct Startup { pub name: String, pub command: String, pub enabled: bool, pub location: String }
#[derive(Serialize)]
pub struct Scan {
    pub score: i32, pub cpu: u32,
    #[serde(rename = "ramPct")] pub ram_pct: u32,
    #[serde(rename = "ramTotalGB")] pub ram_total_gb: f64,
    #[serde(rename = "ramFreeGB")] pub ram_free_gb: f64,
    pub disk: Option<Disk>, pub temp: Temp,
    #[serde(rename = "startupCount")] pub startup_count: usize,
    pub startup: Vec<Startup>, pub processes: Vec<ProcInfo>, pub issues: Vec<Issue>,
    pub platform: String, #[serde(rename = "scannedAt")] pub scanned_at: String,
}
fn gb(b: u64) -> f64 { ((b as f64 / 1073741824.0) * 10.0).round() / 10.0 }
pub fn pretty(name: &str) -> String {
    match name.to_lowercase().trim_end_matches(".exe") {
        "chrome" => "Chrome", "msedge" => "Edge", "firefox" => "Firefox", "code" => "VS Code",
        "explorer" => "File Explorer", "teams" => "Teams", "outlook" => "Outlook", _ => name,
    }.to_string()
}
fn top_processes(sys: &System) -> Vec<ProcInfo> {
    let mut map: HashMap<String, ProcInfo> = HashMap::new();
    for (pid, p) in sys.processes() {
        let name = p.name().to_string_lossy().to_string();
        let e = map.entry(name.clone()).or_insert(ProcInfo { name, mb: 0, count: 0, pid: pid.as_u32() });
        let mb = p.memory() / 1048576;
        if mb > e.mb { e.pid = pid.as_u32(); }
        e.mb += mb; e.count += 1;
    }
    let mut v: Vec<_> = map.into_values().collect();
    v.sort_by(|a, b| b.mb.cmp(&a.mb)); v.truncate(8); v
}
fn temp_dirs() -> Vec<PathBuf> {
    let mut d = vec![std::env::temp_dir()];
    #[cfg(windows)] if let Ok(la) = std::env::var("LOCALAPPDATA") { d.push(PathBuf::from(la).join("Temp")); }
    d.sort(); d.dedup(); d
}
fn dir_size(dir: &PathBuf) -> (u64, u64) {
    let mut bytes = 0u64; let mut files = 0u64;
    for e in walkdir::WalkDir::new(dir).max_depth(6).into_iter().take(30000).flatten() {
        if e.file_type().is_file() { if let Ok(m) = e.metadata() { bytes += m.len(); files += 1; } }
    }
    (bytes, files)
}
fn temp_info() -> Temp {
    let (mut b, mut f) = (0u64, 0u64);
    for d in temp_dirs() { let (x, y) = dir_size(&d); b += x; f += y; }
    Temp { mb: b / 1048576, files: f }
}
#[derive(Serialize)]
pub struct CleanResult { pub removed: u64, #[serde(rename = "freedMB")] pub freed_mb: u64 }
pub fn clean_temp() -> CleanResult {
    let (mut removed, mut freed) = (0u64, 0u64);
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for d in temp_dirs() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                let old = e.metadata().and_then(|m| m.modified()).map(|t| t < cutoff).unwrap_or(false);
                if !old { continue; }
                let size = if p.is_dir() { dir_size(&p).0 } else { e.metadata().map(|m| m.len()).unwrap_or(0) };
                let ok = if p.is_dir() { std::fs::remove_dir_all(&p).is_ok() } else { std::fs::remove_file(&p).is_ok() };
                if ok { removed += 1; freed += size; }
            }
        }
    }
    CleanResult { removed, freed_mb: freed / 1048576 }
}
fn startup_apps() -> Vec<Startup> {
    #[cfg(windows)]
    {
        let out = Command::new("powershell.exe").args(["-NoProfile", "-Command",
            "$a=@{}; foreach($h in 'HKCU:','HKLM:'){ $k=\"$h\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run\"; if(Test-Path $k){ (Get-ItemProperty $k).PSObject.Properties | Where-Object {$_.Name -notmatch '^PS'} | ForEach-Object { $a[$_.Name]=($_.Value[0] -ne 3) } } }; Get-CimInstance Win32_StartupCommand | ForEach-Object { [pscustomobject]@{Name=$_.Name;Command=$_.Command;Location=$_.Location;Enabled=if($a.ContainsKey($_.Name)){$a[$_.Name]}else{$true}} } | ConvertTo-Json -Compress"]).output();
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout);
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
                let arr = if v.is_array() { v.as_array().unwrap().clone() } else { vec![v] };
                return arr.iter().filter_map(|x| Some(Startup {
                    name: x.get("Name")?.as_str()?.to_string(),
                    command: x.get("Command").and_then(|c| c.as_str()).unwrap_or("").to_string(),
                    enabled: x.get("Enabled").and_then(|c| c.as_bool()).unwrap_or(true),
                    location: x.get("Location").and_then(|c| c.as_str()).unwrap_or("").to_string(),
                })).collect();
            }
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        let dir = dirs_home().join(".config/autostart");
        std::fs::read_dir(dir).map(|rd| rd.flatten()
            .filter(|e| e.path().extension().map(|x| x == "desktop").unwrap_or(false))
            .map(|e| { let txt = std::fs::read_to_string(e.path()).unwrap_or_default();
                Startup { name: e.path().file_stem().unwrap_or_default().to_string_lossy().to_string(),
                    command: txt.lines().find(|l| l.starts_with("Exec=")).unwrap_or("").trim_start_matches("Exec=").to_string(),
                    enabled: !txt.contains("X-GNOME-Autostart-enabled=false") && !txt.contains("Hidden=true"),
                    location: e.path().to_string_lossy().to_string() } })
            .collect()).unwrap_or_default()
    }
}
#[cfg(not(windows))]
fn dirs_home() -> PathBuf { PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())) }

pub fn scan() -> Scan {
    let mut sys = System::new_all();
    std::thread::sleep(std::time::Duration::from_millis(500));
    sys.refresh_cpu_usage(); sys.refresh_memory();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let cpu = sys.global_cpu_usage().round() as u32;
    let total = sys.total_memory(); let free = sys.available_memory();
    let ram_pct = if total > 0 { ((1.0 - free as f64 / total as f64) * 100.0).round() as u32 } else { 0 };
    let procs = top_processes(&sys);
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let disk = disks.iter().max_by_key(|d| d.total_space()).map(|d| Disk {
        total_gb: gb(d.total_space()), free_gb: gb(d.available_space()),
        used_pct: if d.total_space() > 0 { ((1.0 - d.available_space() as f64 / d.total_space() as f64) * 100.0).round() as u32 } else { 0 },
    });
    let temp = temp_info(); let startup = startup_apps();
    let mut issues: Vec<Issue> = Vec::new();
    if let Some(hog) = procs.first() {
        if hog.mb > 1024 {
            issues.push(Issue { id: "ram-hog".into(), severity: if hog.mb > 3072 { "high" } else { "medium" }.into(),
                title: format!("{} is using {} GB of memory", pretty(&hog.name), gb(hog.mb * 1048576)),
                detail: if hog.count > 1 { format!("It has {} parts open. Closing unused windows/tabs will free memory instantly.", hog.count) }
                        else { "Closing it when you are not using it will free memory instantly.".into() },
                fix: Some(Fix { label: format!("Close {}", pretty(&hog.name)), action: "kill".into(), pid: Some(hog.pid), name: Some(hog.name.clone()) }) });
        }
    }
    if startup.len() > 8 {
        issues.push(Issue { id: "startup".into(), severity: if startup.len() > 15 { "high" } else { "medium" }.into(),
            title: format!("{} apps start with your computer", startup.len()),
            detail: "Every extra startup app makes your PC slower to switch on. Keep only the ones you truly need.".into(),
            fix: Some(Fix { label: "Show startup apps".into(), action: "show-startup".into(), pid: None, name: None }) });
    }
    if temp.mb > 500 {
        issues.push(Issue { id: "temp".into(), severity: if temp.mb > 2048 { "high" } else { "medium" }.into(),
            title: format!("{} GB of temporary junk files", gb(temp.mb * 1048576)),
            detail: format!("{} leftover files from apps and updates. Safe to remove — apps recreate what they need.", temp.files),
            fix: Some(Fix { label: "Clean now".into(), action: "clean-temp".into(), pid: None, name: None }) });
    }
    if let Some(d) = &disk {
        if d.used_pct > 85 {
            issues.push(Issue { id: "disk".into(), severity: if d.used_pct > 93 { "high" } else { "medium" }.into(),
                title: format!("Your main drive is {}% full", d.used_pct),
                detail: format!("Only {} GB free of {} GB. A nearly-full drive slows everything down. Delete large old downloads first.", d.free_gb, d.total_gb), fix: None });
        }
    }
    if ram_pct > 85 {
        issues.push(Issue { id: "ram".into(), severity: "high".into(), title: format!("Memory is {}% full", ram_pct),
            detail: "Your PC has almost no free memory left, so it keeps swapping to disk. Close some apps.".into(), fix: None });
    }
    let mut score = 100i32;
    for i in &issues { score -= if i.severity == "high" { 14 } else { 8 }; }
    if cpu > 80 { score -= 6; }
    Scan { score: score.clamp(25, 100), cpu, ram_pct, ram_total_gb: gb(total), ram_free_gb: gb(free),
        disk, temp, startup_count: startup.len(), startup: startup.into_iter().take(30).collect(),
        processes: procs, issues, platform: std::env::consts::OS.to_string(),
        scanned_at: chrono::Local::now().to_rfc3339() }
}
#[derive(Serialize)]
pub struct KillResult { pub ok: bool, pub error: Option<String> }
pub fn kill(pid: u32) -> KillResult {
    if pid <= 4 { return KillResult { ok: false, error: Some("That process cannot be closed safely.".into()) }; }
    let mut sys = System::new(); sys.refresh_processes(ProcessesToUpdate::All, true);
    match sys.process(Pid::from_u32(pid)) {
        Some(p) => if p.kill() { KillResult { ok: true, error: None } } else { KillResult { ok: false, error: Some("Could not close it — it may need administrator rights.".into()) } },
        None => KillResult { ok: false, error: Some("That app is already closed.".into()) },
    }
}
#[cfg(test)]
mod tests {
    #[test] fn scan_shape() { let s = super::scan(); assert!(s.score >= 25 && s.score <= 100); assert!(s.ram_total_gb > 0.0); }
    #[test] fn pretty_names() { assert_eq!(super::pretty("chrome.exe"), "Chrome"); }
}

// ---------- Live Task Manager ----------
#[derive(Serialize, Clone)]
pub struct LiveProc { pub name: String, pub pid: u32, pub cpu: f32, pub mb: u64 }
#[derive(Serialize, Clone)]
pub struct Perf {
    pub cpu: u32, #[serde(rename = "ramPct")] pub ram_pct: u32,
    #[serde(rename = "ramUsedGB")] pub ram_used_gb: f64,
    #[serde(rename = "ramTotalGB")] pub ram_total_gb: f64,
    #[serde(rename = "diskMBs")] pub disk_mbs: f64,
    #[serde(rename = "netDownMBs")] pub net_down_mbs: f64,
    #[serde(rename = "netUpMBs")] pub net_up_mbs: f64,
    #[serde(rename = "diskFreeGB")] pub disk_free_gb: f64,
    #[serde(rename = "diskTotalGB")] pub disk_total_gb: f64,
}
#[derive(Serialize)]
pub struct Live { pub processes: Vec<LiveProc>, pub perf: Perf }

struct LiveState {
    sys: System,
    networks: sysinfo::Networks,
    last_net: (u64, u64),
    last_at: std::time::Instant,
    primed: bool,
}
fn live_state() -> &'static std::sync::Mutex<LiveState> {
    static STATE: std::sync::OnceLock<std::sync::Mutex<LiveState>> = std::sync::OnceLock::new();
    STATE.get_or_init(|| std::sync::Mutex::new(LiveState {
        sys: System::new_all(),
        networks: sysinfo::Networks::new_with_refreshed_list(),
        last_net: (0, 0),
        last_at: std::time::Instant::now(),
        primed: false,
    }))
}

pub fn live() -> Live {
    let mut st = live_state().lock().unwrap();
    if !st.primed {
        // CPU% needs two samples.
        st.sys.refresh_cpu_usage();
        st.sys.refresh_processes(ProcessesToUpdate::All, true);
        std::thread::sleep(std::time::Duration::from_millis(350));
        st.primed = true;
        st.last_at = std::time::Instant::now();
        let (mut rx, mut tx) = (0u64, 0u64);
        for (_, n) in st.networks.iter() { rx += n.total_received(); tx += n.total_transmitted(); }
        st.last_net = (rx, tx);
    }
    let elapsed = st.last_at.elapsed().as_secs_f64().max(0.1);
    st.sys.refresh_cpu_usage();
    st.sys.refresh_memory();
    st.sys.refresh_processes(ProcessesToUpdate::All, true);
    st.networks.refresh(true);
    let (mut rx, mut tx) = (0u64, 0u64);
    for (_, n) in st.networks.iter() { rx += n.total_received(); tx += n.total_transmitted(); }
    let net_down = (rx.saturating_sub(st.last_net.0)) as f64 / elapsed / 1048576.0;
    let net_up = (tx.saturating_sub(st.last_net.1)) as f64 / elapsed / 1048576.0;
    st.last_net = (rx, tx);
    st.last_at = std::time::Instant::now();

    let ncpu = st.sys.cpus().len().max(1) as f32;
    let mut disk_bytes = 0u64;
    let mut processes: Vec<LiveProc> = st.sys.processes().iter().map(|(pid, p)| {
        let du = p.disk_usage();
        disk_bytes += du.read_bytes + du.written_bytes;
        LiveProc {
            name: p.name().to_string_lossy().to_string(),
            pid: pid.as_u32(),
            cpu: ((p.cpu_usage() / ncpu) * 10.0).round() / 10.0,
            mb: p.memory() / 1048576,
        }
    }).collect();
    processes.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal)
        .then(b.mb.cmp(&a.mb)));
    processes.truncate(300);

    let total = st.sys.total_memory();
    let free = st.sys.available_memory();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let main_disk = disks.iter().max_by_key(|d| d.total_space());
    Live {
        processes,
        perf: Perf {
            cpu: st.sys.global_cpu_usage().round() as u32,
            ram_pct: if total > 0 { ((1.0 - free as f64 / total as f64) * 100.0).round() as u32 } else { 0 },
            ram_used_gb: gb(total.saturating_sub(free)),
            ram_total_gb: gb(total),
            disk_mbs: ((disk_bytes as f64 / elapsed / 1048576.0) * 100.0).round() / 100.0,
            net_down_mbs: (net_down * 100.0).round() / 100.0,
            net_up_mbs: (net_up * 100.0).round() / 100.0,
            disk_free_gb: main_disk.map(|d| gb(d.available_space())).unwrap_or(0.0),
            disk_total_gb: main_disk.map(|d| gb(d.total_space())).unwrap_or(0.0),
        },
    }
}

// ---------- Startup enable/disable ----------
#[derive(Serialize)]
pub struct ToggleResult { pub ok: bool, pub error: Option<String> }

pub fn startup_toggle(name: &str, location: &str, enable: bool) -> ToggleResult {
    #[cfg(windows)]
    {
        let hive = if location.to_uppercase().contains("HKLM") || location.to_uppercase().contains("HKEY_LOCAL_MACHINE") { "HKLM:" } else { "HKCU:" };
        let first = if enable { 2 } else { 3 };
        let esc = name.replace('\'', "''");
        let script = format!(
            "$k='{hive}\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run'; \
             if(-not (Test-Path $k)){{ New-Item -Path $k -Force | Out-Null }}; \
             Set-ItemProperty -Path $k -Name '{esc}' -Value ([byte[]]({first},0,0,0,0,0,0,0,0,0,0,0))");
        match Command::new("powershell.exe").args(["-NoProfile", "-Command", &script]).output() {
            Ok(o) if o.status.success() => ToggleResult { ok: true, error: None },
            Ok(o) => ToggleResult { ok: false, error: Some(format!("Windows refused: {}", String::from_utf8_lossy(&o.stderr).trim())) },
            Err(e) => ToggleResult { ok: false, error: Some(e.to_string()) },
        }
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        let path = PathBuf::from(location);
        match std::fs::read_to_string(&path) {
            Ok(txt) => {
                let mut lines: Vec<String> = txt.lines()
                    .filter(|l| !l.starts_with("X-GNOME-Autostart-enabled=") && !l.starts_with("Hidden="))
                    .map(|l| l.to_string()).collect();
                if !enable { lines.push("X-GNOME-Autostart-enabled=false".into()); }
                match std::fs::write(&path, lines.join("\n") + "\n") {
                    Ok(_) => ToggleResult { ok: true, error: None },
                    Err(e) => ToggleResult { ok: false, error: Some(e.to_string()) },
                }
            }
            Err(e) => ToggleResult { ok: false, error: Some(e.to_string()) },
        }
    }
}

#[cfg(test)]
mod live_tests {
    #[test]
    fn live_shape() {
        let l = super::live();
        assert!(!l.processes.is_empty());
        assert!(l.perf.ram_total_gb > 0.0);
        assert!(l.processes.iter().all(|p| p.pid > 0));
    }
}
