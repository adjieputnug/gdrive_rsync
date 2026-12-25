use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

pub const RC_ADDR: &str = "127.0.0.1:5572";
pub const HISTORY_MAX: usize = 8;

#[derive(Default, Deserialize, Clone)]
pub struct TransferItem {
    pub name: Option<String>,
    pub size: Option<u64>,
    pub bytes: Option<u64>,
    pub percentage: Option<f64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
}

#[derive(Default, Deserialize, Clone)]
pub struct CoreStats {
    pub bytes: Option<u64>,
    pub speed: Option<f64>,
    pub errors: Option<u64>,
    pub transferring: Option<Vec<TransferItem>>,
}

#[derive(Default, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DiskCacheStats {
    pub bytes_used: Option<u64>,
    pub files: Option<u64>,
    pub uploads_queued: Option<u64>,
}

#[derive(Default, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MetadataCacheStats {
    pub files: Option<u64>,
}

#[derive(Default, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VfsStats {
    pub disk_cache: Option<DiskCacheStats>,
    pub metadata_cache: Option<MetadataCacheStats>,
}

#[derive(Default, Deserialize, Clone)]
pub struct QueueItem {
    pub name: Option<String>,
    pub size: Option<u64>,
    pub uploading: Option<bool>,
}

#[derive(Default, Deserialize)]
struct QueueResp {
    queue: Option<Vec<QueueItem>>,
}

#[derive(Clone)]
pub struct HistoryEntry {
    pub name: String,
    pub timestamp: String,
    pub size: u64,
}

#[derive(Clone, Default)]
pub struct MonitorState {
    pub initialized: bool,
    pub connected: bool,
    pub core: CoreStats,
    pub vfs: VfsStats,
    pub queue: Vec<QueueItem>,
    pub history: VecDeque<HistoryEntry>,
}

#[derive(Default)]
pub struct SharedMonitor {
    pub state: MonitorState,
    prev_active: HashMap<String, u64>,
}

pub type SharedState = Arc<Mutex<SharedMonitor>>;

fn rc_post<T: for<'de> Deserialize<'de>>(endpoint: &str) -> Option<T> {
    let mut stream = TcpStream::connect(RC_ADDR).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!(
        "POST /{} HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}",
        endpoint, RC_ADDR
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp).ok()?;
    let (_hdr, body) = resp.split_once("\r\n\r\n")?;
    serde_json::from_str::<T>(body).ok()
}

pub fn rc_post_fire(endpoint: &str, json_body: &str) {
    if let Ok(mut stream) = TcpStream::connect(RC_ADDR) {
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let req = format!(
            "POST /{} HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            endpoint,
            RC_ADDR,
            json_body.len(),
            json_body
        );
        let _ = stream.write_all(req.as_bytes());
    }
}

fn local_hms() -> String {
    if let Ok(out) = Command::new("date").arg("+%H:%M:%S").output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    "done".into()
}

pub fn poll_and_update(shared: &SharedState) -> MonitorState {
    let core_opt = rc_post::<CoreStats>("core/stats");
    let (connected, core, vfs, queue) = match core_opt {
        Some(core) => {
            let vfs = rc_post::<VfsStats>("vfs/stats").unwrap_or_default();
            let queue = rc_post::<QueueResp>("vfs/queue")
                .and_then(|q| q.queue)
                .unwrap_or_default();
            (true, core, vfs, queue)
        }
        None => (false, CoreStats::default(), VfsStats::default(), Vec::new()),
    };

    let mut guard = shared.lock().unwrap();
    guard.state.initialized = true;
    guard.state.connected = connected;
    if connected {
        let mut current_active = HashMap::new();
        if let Some(transfers) = &core.transferring {
            for t in transfers {
                if let Some(name) = &t.name {
                    current_active.insert(name.clone(), t.size.unwrap_or(0));
                }
            }
        }

        let completed: Vec<(String, u64)> = guard
            .prev_active
            .iter()
            .filter(|(name, _)| !current_active.contains_key(*name))
            .map(|(n, s)| (n.clone(), *s))
            .collect();

        if !completed.is_empty() {
            let ts = local_hms();
            for (name, size) in completed {
                guard.state.history.retain(|h| h.name != name);
                guard.state.history.push_front(HistoryEntry {
                    name,
                    timestamp: ts.clone(),
                    size,
                });
                while guard.state.history.len() > HISTORY_MAX {
                    guard.state.history.pop_back();
                }
            }
        }
        guard.prev_active = current_active;
        guard.state.core = core;
        guard.state.vfs = vfs;
        guard.state.queue = queue;
    } else {
        guard.state.core = CoreStats::default();
        guard.state.vfs = VfsStats::default();
        guard.state.queue.clear();
    }
    guard.state.clone()
}

pub fn human_bytes(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if v < 1024.0 || unit == "TiB" {
            return if unit == "B" {
                format!("{:.0} {}", v, unit)
            } else {
                format!("{:.1} {}", v, unit)
            };
        }
        v /= 1024.0;
    }
    format!("{} B", n)
}

pub fn human_eta(sec: Option<u64>) -> String {
    let Some(s) = sec else {
        return "-".into();
    };
    if s < 60 {
        format!("{}s", s)
    } else if s < 3600 {
        format!("{}m {}s", s / 60, s % 60)
    } else {
        format!("{}h {}m", s / 3600, (s % 3600) / 60)
    }
}
