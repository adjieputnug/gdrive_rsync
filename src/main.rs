//! Google Drive Sync Monitor (Rust)
//! Lightweight pure-D-Bus StatusNotifierItem tray monitor for rclone Google Drive mount.

use std::env;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

use ksni::blocking::TrayMethods;
use ksni::{Icon, MenuItem, ToolTip};
use serde::Deserialize;

const RC_ADDR: &str = "127.0.0.1:5572";
const POLL_SEC: u64 = 3;

#[derive(Default, Deserialize, Clone)]
struct TransferItem {
    name: Option<String>,
    size: Option<u64>,
    bytes: Option<u64>,
    percentage: Option<f64>,
    eta: Option<u64>,
}

#[derive(Default, Deserialize, Clone)]
struct CoreStats {
    bytes: Option<u64>,
    speed: Option<f64>,
    errors: Option<u64>,
    transferring: Option<Vec<TransferItem>>,
}

#[derive(Default, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct DiskCacheStats {
    bytes_used: Option<u64>,
    files: Option<u64>,
    uploads_queued: Option<u64>,
    uploads_in_progress: Option<u64>,
}

#[derive(Default, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct VfsStats {
    disk_cache: Option<DiskCacheStats>,
}

#[derive(Clone, Default)]
struct MonitorState {
    connected: bool,
    core: CoreStats,
    vfs: VfsStats,
}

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

fn rc_post_fire(endpoint: &str) {
    if let Ok(mut stream) = TcpStream::connect(RC_ADDR) {
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let req = format!(
            "POST /{} HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}",
            endpoint, RC_ADDR
        );
        let _ = stream.write_all(req.as_bytes());
    }
}

fn poll_rclone() -> MonitorState {
    match rc_post::<CoreStats>("core/stats") {
        Some(core) => {
            let vfs = rc_post::<VfsStats>("vfs/stats").unwrap_or_default();
            MonitorState {
                connected: true,
                core,
                vfs,
            }
        }
        None => MonitorState::default(),
    }
}

fn human_bytes(n: u64) -> String {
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

fn human_eta(sec: Option<u64>) -> String {
    let Some(s) = sec else { return "-".into(); };
    if s < 60 {
        format!("{}s", s)
    } else if s < 3600 {
        format!("{}m {}s", s / 60, s % 60)
    } else {
        format!("{}h {}m", s / 3600, (s % 3600) / 60)
    }
}

fn load_tray_icons() -> Vec<Icon> {
    let home = env::var("HOME").unwrap_or_default();
    let candidates = [
        PathBuf::from(&home).join(".local/share/icons/gdrive-sync-monitor.png"),
        PathBuf::from(&home).join(".local/share/icons/hicolor/48x48/apps/gdrive-sync-monitor.png"),
    ];
    for path in candidates {
        let Ok(file) = File::open(&path) else { continue; };
        let decoder = png::Decoder::new(BufReader::new(file));
        let Ok(mut reader) = decoder.read_info() else { continue; };
        let mut buf = vec![0; reader.output_buffer_size()];
        let Ok(info) = reader.next_frame(&mut buf) else { continue; };
        let bytes = &buf[..info.buffer_size()];
        let mut argb = Vec::with_capacity((info.width * info.height * 4) as usize);
        match info.color_type {
            png::ColorType::Rgba => {
                for px in bytes.chunks_exact(4) {
                    argb.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
                }
            }
            png::ColorType::Rgb => {
                for px in bytes.chunks_exact(3) {
                    argb.extend_from_slice(&[255, px[0], px[1], px[2]]);
                }
            }
            _ => continue,
        }
        return vec![Icon {
            width: info.width as i32,
            height: info.height as i32,
            data: argb,
        }];
    }
    Vec::new()
}

struct GdriveTray {
    state: MonitorState,
    icons: Vec<Icon>,
    gdrive_dir: String,
}

impl ksni::Tray for GdriveTray {
    fn id(&self) -> String {
        "gdrive-sync-monitor".into()
    }

    fn title(&self) -> String {
        "Google Drive Sync Monitor".into()
    }

    fn icon_name(&self) -> String {
        if self.icons.is_empty() {
            "gdrive-sync-monitor".into()
        } else {
            String::new()
        }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        if !self.state.connected {
            return ToolTip {
                title: "Google Drive Sync Monitor".into(),
                description: "rclone Disconnected".into(),
                ..Default::default()
            };
        }
        let active = self.state.core.transferring.as_ref().map(|v| v.len()).unwrap_or(0);
        let speed = self.state.core.speed.unwrap_or(0.0) as u64;
        let cache = self.state.vfs.disk_cache.as_ref();
        let queued = cache.and_then(|c| c.uploads_queued).unwrap_or(0);
        let used = cache.and_then(|c| c.bytes_used).unwrap_or(0);
        let desc = if active > 0 {
            format!("Syncing {} file(s) @ {}/s | Cache: {}", active, human_bytes(speed), human_bytes(used))
        } else if queued > 0 {
            format!("Uploads queued: {} | Cache: {}", queued, human_bytes(used))
        } else {
            format!("Connected — Idle | Cache: {}", human_bytes(used))
        };
        ToolTip {
            title: "Google Drive Sync Monitor".into(),
            description: desc,
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
        let _ = Command::new("xdg-open").arg(&self.gdrive_dir).spawn();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        use ksni::menu::*;
        let mut items: Vec<MenuItem<Self>> = Vec::new();
        if !self.state.connected {
            items.push(StandardItem {
                label: "Status: rclone Disconnected".into(),
                enabled: false,
                ..Default::default()
            }.into());
        } else {
            let transfers = self.state.core.transferring.as_deref().unwrap_or(&[]);
            let speed = self.state.core.speed.unwrap_or(0.0) as u64;
            let status_lbl = if transfers.is_empty() {
                "Status: Connected — Idle".to_string()
            } else {
                format!("Status: Syncing {} file(s) @ {}/s", transfers.len(), human_bytes(speed))
            };
            items.push(StandardItem { label: status_lbl, enabled: false, ..Default::default() }.into());

            if !transfers.is_empty() {
                items.push(MenuItem::Separator);
                for tr in transfers.iter().take(5) {
                    let name = tr.name.as_deref().unwrap_or("unknown");
                    let pct = tr.percentage.unwrap_or(0.0);
                    let done = human_bytes(tr.bytes.unwrap_or(0));
                    let total = human_bytes(tr.size.unwrap_or(0));
                    let eta = human_eta(tr.eta);
                    items.push(StandardItem {
                        label: format!("{} ({:.0}%, {}/{}, ETA {})", name, pct, done, total, eta),
                        enabled: false,
                        ..Default::default()
                    }.into());
                }
            }

            if let Some(dc) = &self.state.vfs.disk_cache {
                items.push(MenuItem::Separator);
                items.push(StandardItem {
                    label: format!(
                        "VFS Cache: {} ({} files) | Queued: {} | Uploading: {}",
                        human_bytes(dc.bytes_used.unwrap_or(0)),
                        dc.files.unwrap_or(0),
                        dc.uploads_queued.unwrap_or(0),
                        dc.uploads_in_progress.unwrap_or(0),
                    ),
                    enabled: false,
                    ..Default::default()
                }.into());
            }

            items.push(StandardItem {
                label: format!(
                    "Transferred: {} | Errors: {}",
                    human_bytes(self.state.core.bytes.unwrap_or(0)),
                    self.state.core.errors.unwrap_or(0),
                ),
                enabled: false,
                ..Default::default()
            }.into());
        }

        items.push(MenuItem::Separator);
        items.push(StandardItem {
            label: "Open Google Drive Folder".into(),
            icon_name: "folder-open".into(),
            activate: Box::new(|this: &mut Self, _| {
                let _ = Command::new("xdg-open").arg(&this.gdrive_dir).spawn();
            }),
            ..Default::default()
        }.into());
        items.push(StandardItem {
            label: "Refresh VFS Cache".into(),
            icon_name: "view-refresh".into(),
            activate: Box::new(|_, _| {
                thread::spawn(|| rc_post_fire("vfs/refresh"));
            }),
            ..Default::default()
        }.into());
        items.push(StandardItem {
            label: "Restart rclone Mount".into(),
            icon_name: "system-reboot".into(),
            activate: Box::new(|_, _| {
                let _ = Command::new("systemctl")
                    .args(["--user", "restart", "rclone-gdrive.service"])
                    .spawn();
            }),
            ..Default::default()
        }.into());
        items.push(MenuItem::Separator);
        items.push(StandardItem {
            label: "Quit".into(),
            icon_name: "application-exit".into(),
            activate: Box::new(|_, _| std::process::exit(0)),
            ..Default::default()
        }.into());
        items
    }
}

fn main() {
    let home = env::var("HOME").unwrap_or_default();
    let gdrive_dir = format!("{}/GoogleDrive", home);
    let tray = GdriveTray {
        state: poll_rclone(),
        icons: load_tray_icons(),
        gdrive_dir,
    };

    let handle = tray.spawn().expect("Failed to register gdrive-sync-monitor SNI tray");

    loop {
        thread::sleep(Duration::from_secs(POLL_SEC));
        let st = poll_rclone();
        handle.update(|t| {
            t.state = st;
        });
    }
}
