mod file;
mod lock;
mod net;
mod pc;

use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn pc_scan() -> pc::Scan { tauri::async_runtime::spawn_blocking(pc::scan).await.unwrap() }
#[tauri::command]
async fn pc_clean_temp() -> pc::CleanResult { tauri::async_runtime::spawn_blocking(pc::clean_temp).await.unwrap() }
#[tauri::command]
fn pc_kill(pid: u32) -> pc::KillResult { pc::kill(pid) }
#[tauri::command]
async fn net_diagnose() -> net::Diagnose { tauri::async_runtime::spawn_blocking(net::diagnose).await.unwrap() }
#[tauri::command]
async fn net_speed(app: tauri::AppHandle) -> net::Speed {
    tauri::async_runtime::spawn_blocking(move || {
        net::speed_test(|p| { let _ = app.emit("net-speed-progress", p); })
    }).await.unwrap()
}
#[tauri::command]
async fn file_pick(app: tauri::AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_file().map(|p| p.to_string())
}
#[tauri::command]
async fn file_inspect(path: String) -> Result<file::Info, String> {
    tauri::async_runtime::spawn_blocking(move || file::inspect(&path)).await.unwrap()
}
#[tauri::command]
async fn file_convert(path: String, action: String) -> file::ConvertResult {
    tauri::async_runtime::spawn_blocking(move || file::convert(&path, &action)).await.unwrap()
}
#[tauri::command]
async fn pc_live() -> pc::Live { tauri::async_runtime::spawn_blocking(pc::live).await.unwrap() }
#[tauri::command]
async fn pc_startup_toggle(name: String, location: String, enable: bool) -> pc::ToggleResult {
    tauri::async_runtime::spawn_blocking(move || pc::startup_toggle(&name, &location, enable)).await.unwrap()
}
#[tauri::command]
async fn file_pick_folder(app: tauri::AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_folder().map(|p| p.to_string())
}
#[tauri::command]
async fn file_lock_check(path: String) -> Result<lock::LockInfo, String> {
    tauri::async_runtime::spawn_blocking(move || lock::check(&path)).await.unwrap()
}
#[tauri::command]
async fn file_delete(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || lock::delete_file(&path)).await.unwrap()
}
#[tauri::command]
fn shell_show(path: String) {
    #[cfg(windows)] { let _ = std::process::Command::new("explorer").args(["/select,", &path]).spawn(); }
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").args(["-R", &path]).spawn(); }
    #[cfg(target_os = "linux")] {
        let dir = std::path::Path::new(&path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or(path);
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}
#[tauri::command]
fn shell_open(app: tauri::AppHandle, path: String) {
    use tauri_plugin_opener::OpenerExt;
    let _ = app.opener().open_path(path, None::<&str>);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Screenshot mode for verification: BAGDETASK_SHOT=1
            if let Ok(page) = std::env::var("BAGDETASK_SHOT_PAGE") {
                if let Some(win) = app.get_webview_window("main") {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                        let js = match page.as_str() {
                            "processes" => "window.__go('pc'); pcTab('processes')".to_string(),
                            "performance" => "window.__go('pc'); pcTab('performance')".to_string(),
                            "file" => "window.__go('file')".to_string(),
                            other => format!("window.__go('{}')", other),
                        };
                        let _ = win.eval(js);
                    });
                }
            }
            if std::env::var("BAGDETASK_SHOT").is_ok() {
                if let Some(win) = app.get_webview_window("main") {
                    let win2 = win.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(6));
                        for page in ["overview", "pc", "file", "net"] {
                            let _ = win2.eval(format!("window.__go && window.__go('{}')", page));
                            std::thread::sleep(std::time::Duration::from_millis(2500));
                            let w = win2.clone();
                            let page = page.to_string();
                            let _ = win2.run_on_main_thread(move || {
                                // capture via webview snapshot is platform-specific; marker file only
                                let _ = std::fs::write(std::env::temp_dir().join(format!("bagdetask-visited-{}.txt", page)), "ok");
                                let _ = w;
                            });
                        }
                        std::process::exit(0);
                    });
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pc_scan, pc_clean_temp, pc_kill, pc_live, pc_startup_toggle, net_diagnose, net_speed,
            file_pick, file_pick_folder, file_lock_check, file_delete, file_inspect, file_convert, shell_show, shell_open
        ])
        .run(tauri::generate_context!())
        .expect("error while running BagdeTask");
}
