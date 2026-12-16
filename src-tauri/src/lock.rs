//! File Doctor lock hunter: which program is using this file/folder?
//! Windows: Restart Manager API. Linux: /proc/*/fd scan.
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Debug)]
pub struct LockProc {
    pub name: String,
    pub pid: u32,
    pub exe: String,
    #[serde(rename = "appName")]
    pub app_name: String,
}
#[derive(Serialize, Clone, Debug)]
pub struct LockInfo {
    pub path: String,
    pub name: String,
    #[serde(rename = "isFolder")]
    pub is_folder: bool,
    pub locked: bool,
    pub processes: Vec<LockProc>,
    pub note: String,
}

pub fn check(path: &str) -> Result<LockInfo, String> {
    let p = Path::new(path);
    if !p.exists() {
        return Err("That file or folder does not exist any more.".into());
    }
    let is_folder = p.is_dir();
    let processes = find_lockers(p);
    let locked = !processes.is_empty();
    let note = if locked {
        "Stop the program below, then you can delete or move this file.".into()
    } else {
        "No program is using it right now. It is safe to delete or move.".into()
    };
    Ok(LockInfo {
        path: path.to_string(),
        name: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.into()),
        is_folder,
        locked,
        processes,
        note,
    })
}

#[cfg(windows)]
fn find_lockers(p: &Path) -> Vec<LockProc> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::System::RestartManager::*;
    let mut out: Vec<LockProc> = Vec::new();
    // Collect target files: the file itself, or files inside a folder (capped).
    let mut targets: Vec<String> = Vec::new();
    if p.is_dir() {
        for e in walkdir::WalkDir::new(p).max_depth(4).into_iter().flatten() {
            if e.file_type().is_file() {
                targets.push(e.path().to_string_lossy().to_string());
                if targets.len() >= 200 { break; }
            }
        }
        if targets.is_empty() { targets.push(p.to_string_lossy().to_string()); }
    } else {
        targets.push(p.to_string_lossy().to_string());
    }
    unsafe {
        let mut session: u32 = 0;
        let mut key = [0u16; 64];
        if RmStartSession(&mut session, 0, PWSTR(key.as_mut_ptr())).is_err() {
            return out;
        }
        let wide: Vec<Vec<u16>> = targets.iter()
            .map(|t| t.encode_utf16().chain(std::iter::once(0)).collect())
            .collect();
        let ptrs: Vec<PCWSTR> = wide.iter().map(|w| PCWSTR(w.as_ptr())).collect();
        if RmRegisterResources(session, Some(&ptrs), None, None).is_ok() {
            let mut needed: u32 = 0;
            let mut count: u32 = 0;
            let mut reasons: u32 = 0;
            let _ = RmGetList(session, &mut needed, &mut count, None, &mut reasons);
            if needed > 0 {
                let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
                count = needed;
                if RmGetList(session, &mut needed, &mut count, Some(infos.as_mut_ptr()), &mut reasons).is_ok() {
                    for info in infos.iter().take(count as usize) {
                        let pid = info.Process.dwProcessId;
                        if pid == std::process::id() { continue; }
                        let app = String::from_utf16_lossy(
                            &info.strAppName[..info.strAppName.iter().position(|&c| c == 0).unwrap_or(info.strAppName.len())],
                        );
                        let (name, exe) = proc_name_exe(pid);
                        if out.iter().any(|x: &LockProc| x.pid == pid) { continue; }
                        out.push(LockProc {
                            name: if name.is_empty() { app.clone() } else { name },
                            pid,
                            exe,
                            app_name: app,
                        });
                    }
                }
            }
        }
        let _ = RmEndSession(session);
    }
    out
}

#[cfg(not(windows))]
fn find_lockers(p: &Path) -> Vec<LockProc> {
    let canon = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let mut out: Vec<LockProc> = Vec::new();
    let me = std::process::id();
    let Ok(rd) = std::fs::read_dir("/proc") else { return out };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<u32>() else { continue };
        if pid == me { continue; }
        let fd_dir = entry.path().join("fd");
        let Ok(fds) = std::fs::read_dir(&fd_dir) else { continue };
        let mut hit = false;
        for fd in fds.flatten() {
            if let Ok(target) = std::fs::read_link(fd.path()) {
                let t = target.to_string_lossy().trim_end_matches(" (deleted)").to_string();
                let tp = Path::new(&t);
                if tp == canon || (canon.is_dir() && tp.starts_with(&canon)) {
                    hit = true;
                    break;
                }
            }
        }
        if hit {
            let (pname, exe) = proc_name_exe(pid);
            out.push(LockProc { name: pname.clone(), pid, exe, app_name: pname });
        }
    }
    out
}

fn proc_name_exe(pid: u32) -> (String, String) {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
    match sys.process(Pid::from_u32(pid)) {
        Some(p) => (
            p.name().to_string_lossy().to_string(),
            p.exe().map(|e| e.to_string_lossy().to_string()).unwrap_or_default(),
        ),
        None => (String::new(), String::new()),
    }
}

pub fn delete_file(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if p.is_dir() {
        return Err("For safety BagdeTask only deletes single files, not folders.".into());
    }
    std::fs::remove_file(p).map_err(|e| {
        format!("Could not delete it ({e}). A program may still be using it — check again above.")
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn detects_process_holding_file() {
        let dir = std::env::temp_dir().join("bagdetask-lock-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("locked.txt");
        std::fs::write(&file, "hello").unwrap();
        // Child shell holds the file open on fd 3.
        let mut child = std::process::Command::new("sh")
            .args(["-c", &format!("exec 3<{}; exec sleep 10", file.display())])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let info = super::check(&file.to_string_lossy()).unwrap();
        let found = info.processes.iter().any(|p| p.pid == child.id());
        let _ = child.kill();
        let _ = child.wait();
        assert!(info.locked, "expected locked, got {:?}", info.processes);
        assert!(found, "child pid {} not in {:?}", child.id(), info.processes);
        // After the holder stops, file is free and deletable.
        std::thread::sleep(std::time::Duration::from_millis(200));
        let info2 = super::check(&file.to_string_lossy()).unwrap();
        assert!(!info2.locked, "still locked: {:?}", info2.processes);
        super::delete_file(&file.to_string_lossy()).unwrap();
        assert!(!file.exists());
    }
}
