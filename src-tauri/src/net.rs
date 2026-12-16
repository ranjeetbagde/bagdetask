use serde::Serialize;
use std::io::Read;
use std::net::{TcpStream, ToSocketAddrs};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone)]
pub struct Node { pub id: String, pub label: String, pub status: String, pub detail: String }
#[derive(Serialize)]
pub struct Wifi { pub connected: bool, #[serde(rename = "signalPct")] pub signal_pct: Option<u32>, pub ssid: String }
#[derive(Serialize)]
pub struct Diagnose {
    pub chain: Vec<Node>, pub verdict: String, pub culprit: String, pub wifi: Wifi,
    pub gateway: Option<String>, #[serde(rename = "routerMs")] pub router_ms: Option<u64>,
    #[serde(rename = "internetMs")] pub internet_ms: Option<u64>, #[serde(rename = "dnsOk")] pub dns_ok: bool,
}
fn run(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}
fn ping(host: &str) -> Option<u64> {
    let out = if cfg!(windows) { run("ping", &["-n", "3", "-w", "2000", host]) } else { run("ping", &["-c", "3", "-W", "2", host]) };
    let mut times = Vec::new();
    for part in out.split("time") {
        let p = part.trim_start_matches(['=', '<']);
        if let Some(num) = p.split("ms").next() { if let Ok(v) = num.trim().parse::<f64>() { times.push(v); } }
    }
    if times.is_empty() { None } else { Some((times.iter().sum::<f64>() / times.len() as f64).round() as u64) }
}
fn tcp_ok(host: &str, port: u16) -> bool {
    format!("{}:{}", host, port).to_socket_addrs().ok()
        .and_then(|mut a| a.next())
        .map(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(4)).is_ok())
        .unwrap_or(false)
}
fn gateway() -> Option<String> {
    let out = if cfg!(windows) {
        run("powershell.exe", &["-NoProfile", "-Command", "(Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric | Select-Object -First 1).NextHop"])
    } else { run("ip", &["route", "show", "default"]) };
    out.split_whitespace().find(|w| w.parse::<std::net::Ipv4Addr>().is_ok()).map(|s| s.to_string())
}
fn wifi() -> Wifi {
    if cfg!(windows) {
        let out = run("netsh", &["wlan", "show", "interfaces"]);
        let mut signal = None; let mut ssid = String::new();
        for line in out.lines() {
            let l = line.trim();
            if l.starts_with("Signal") { signal = l.split(':').nth(1).and_then(|s| s.trim().trim_end_matches('%').parse().ok()); }
            if l.starts_with("SSID") && !l.starts_with("BSSID") { ssid = l.splitn(2, ':').nth(1).unwrap_or("").trim().to_string(); }
        }
        return Wifi { connected: signal.is_some(), signal_pct: signal, ssid };
    }
    let out = run("nmcli", &["-t", "-f", "ACTIVE,SSID,SIGNAL", "dev", "wifi"]);
    for line in out.lines() {
        if line.starts_with("yes:") {
            let p: Vec<&str> = line.split(':').collect();
            return Wifi { connected: true, signal_pct: p.get(2).and_then(|s| s.parse().ok()), ssid: p.get(1).unwrap_or(&"").to_string() };
        }
    }
    Wifi { connected: false, signal_pct: None, ssid: String::new() }
}
pub fn diagnose() -> Diagnose {
    let gw = gateway();
    let w = wifi();
    let gw_ping = gw.as_deref().and_then(ping);
    let net_ping = ping("1.1.1.1");
    let dns_ok = "example.com:80".to_socket_addrs().is_ok();
    let internet_up = net_ping.is_some() || tcp_ok("1.1.1.1", 443); // many networks block ping
    let wifi_status = if !w.connected { "unknown" } else if w.signal_pct.unwrap_or(0) >= 60 { "ok" } else if w.signal_pct.unwrap_or(0) >= 35 { "weak" } else { "bad" };
    let chain = vec![
        Node { id: "pc".into(), label: "This PC".into(), status: "ok".into(), detail: "Working".into() },
        Node { id: "wifi".into(), label: if w.connected && !w.ssid.is_empty() { format!("Wi-Fi · {}", w.ssid) } else { "Connection".into() },
               status: wifi_status.into(), detail: if w.connected { format!("Signal {}%", w.signal_pct.unwrap_or(0)) } else { "Wired or unknown".into() } },
        Node { id: "router".into(), label: "Router".into(),
               status: if gw_ping.is_some() { if gw_ping.unwrap() > 50 { "weak" } else { "ok" } } else if internet_up { "ok" } else { "bad" }.into(),
               detail: gw_ping.map(|m| format!("{} ms", m)).unwrap_or_else(|| if internet_up { "Connected".into() } else { "Not responding".into() }) },
        Node { id: "internet".into(), label: "Internet".into(),
               status: if internet_up { if net_ping.map(|m| m > 150).unwrap_or(false) { "weak" } else { "ok" } } else { "bad" }.into(),
               detail: net_ping.map(|m| format!("{} ms", m)).unwrap_or_else(|| if internet_up { "Connected".into() } else { "Unreachable".into() }) },
    ];
    let (culprit, verdict) = if gw_ping.is_none() && !internet_up {
        ("router", "Your router is not responding. Restart the router (unplug 30 seconds), then check again.".to_string())
    } else if !internet_up {
        ("isp", "Your router works, but the internet beyond it is down. This is your provider (ISP) — wait a while or call them.".to_string())
    } else if !dns_ok {
        ("dns", "Internet works but website names are not resolving (DNS problem). Restarting the router usually fixes this.".to_string())
    } else if w.connected && w.signal_pct.unwrap_or(100) < 45 {
        ("wifi", format!("Your Wi-Fi signal is weak ({}%). Move closer to the router or remove walls/floors between you and it. Your internet itself is fine.", w.signal_pct.unwrap_or(0)))
    } else if net_ping.map(|m| m > 150).unwrap_or(false) {
        ("isp", format!("Internet is reachable but slow to respond ({} ms). Your provider may be congested right now.", net_ping.unwrap()))
    } else {
        ("none", "Everything looks healthy. If one website is slow, the problem is likely that website, not your connection.".to_string())
    };
    Diagnose { chain, verdict, culprit: culprit.to_string(), wifi: w, gateway: gw, router_ms: gw_ping, internet_ms: net_ping, dns_ok }
}
#[derive(Serialize)]
pub struct Speed { pub ok: bool, #[serde(rename = "downloadMbps")] pub download_mbps: Option<f64>, pub error: Option<String> }
pub fn speed_test<F: Fn(u32)>(on_progress: F) -> Speed {
    let bytes: u64 = 10_000_000;
    let url = format!("https://speed.cloudflare.com/__down?bytes={}", bytes);
    let t0 = Instant::now();
    match ureq::get(&url).call() {
        Ok(resp) => {
            let mut reader = resp.into_reader();
            let mut buf = [0u8; 65536]; let mut got: u64 = 0;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => { got += n as u64; on_progress(((got * 100 / bytes).min(100)) as u32); }
                    Err(e) => return Speed { ok: false, download_mbps: None, error: Some(e.to_string()) },
                }
            }
            let secs = t0.elapsed().as_secs_f64();
            Speed { ok: got > 0, download_mbps: Some(((got as f64 * 8.0 / secs / 1e6) * 10.0).round() / 10.0), error: None }
        }
        Err(e) => Speed { ok: false, download_mbps: None, error: Some(e.to_string()) },
    }
}
#[cfg(test)]
mod tests {
    #[test] fn diagnose_shape() { let d = super::diagnose(); assert_eq!(d.chain.len(), 4); assert!(d.verdict.len() > 10); }
}
