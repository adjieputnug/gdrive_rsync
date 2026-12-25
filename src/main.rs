//! Google Drive Sync Monitor (Rust)
//! Cross-distro System Tray + bottom-right Mini Status popup for rclone Google Drive mount.

mod offline;
mod popup;
mod rclone;
mod render;

use std::env;
use std::io::{Cursor, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ksni::blocking::TrayMethods;
use ksni::{Icon, MenuItem, ToolTip};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, PremultipliedColorU8, Transform};

use popup::{PopupCommand, PopupHandle, create_popup_channel, run_event_loop};
use rclone::{MonitorState, SharedMonitor, human_bytes, human_eta, poll_and_update, rc_post_fire};

const ICON_PNG: &[u8] = include_bytes!("../assets/google-drive.png");
const POLL_SEC: u64 = 1;

fn socket_path() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR") {
        PathBuf::from(dir).join("gdrive-sync-monitor.sock")
    } else {
        PathBuf::from(format!("/tmp/gdrive-sync-monitor-{}.sock", std::process::id()))
    }
}

fn try_signal_existing(background: bool) -> bool {
    let sock = socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return false;
    };
    if !background {
        let _ = stream.write_all(b"toggle");
    } else {
        let _ = stream.write_all(b"noop");
    }
    true
}

fn load_tray_icons() -> Vec<Icon> {
    let decoder = png::Decoder::new(Cursor::new(ICON_PNG));
    let Ok(mut reader) = decoder.read_info() else {
        return Vec::new();
    };
    let mut buf = vec![0; reader.output_buffer_size()];
    let Ok(info) = reader.next_frame(&mut buf) else {
        return Vec::new();
    };
    let bytes = &buf[..info.buffer_size()];
    let Some(mut src_pix) = Pixmap::new(info.width, info.height) else {
        return Vec::new();
    };
    for (px, dst) in bytes.chunks_exact(4).zip(src_pix.pixels_mut().iter_mut()) {
        if let Some(c) = PremultipliedColorU8::from_rgba(
            ((px[0] as u16 * px[3] as u16) / 255) as u8,
            ((px[1] as u16 * px[3] as u16) / 255) as u8,
            ((px[2] as u16 * px[3] as u16) / 255) as u8,
            px[3],
        ) {
            *dst = c;
        }
    }

    let mut out = Vec::new();
    for sz in [24u32, 32, 48, 64] {
        let Some(mut dst_pix) = Pixmap::new(sz, sz) else { continue; };
        let sx = sz as f32 / info.width as f32;
        let sy = sz as f32 / info.height as f32;
        dst_pix.draw_pixmap(
            0,
            0,
            src_pix.as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            },
            Transform::from_scale(sx, sy),
            None,
        );
        let mut argb = Vec::with_capacity((sz * sz * 4) as usize);
        for p in dst_pix.pixels() {
            let a = p.alpha();
            if a == 0 {
                argb.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                // Un-premultiply back to straight ARGB32 for StatusNotifierItem IconPixmap
                let r = ((p.red() as u16 * 255) / a as u16).min(255) as u8;
                let g = ((p.green() as u16 * 255) / a as u16).min(255) as u8;
                let b = ((p.blue() as u16 * 255) / a as u16).min(255) as u8;
                argb.extend_from_slice(&[a, r, g, b]);
            }
        }
        out.push(Icon {
            width: sz as i32,
            height: sz as i32,
            data: argb,
        });
    }
    out
}

struct GdriveTray {
    state: MonitorState,
    icons: Vec<Icon>,
    gdrive_dir: String,
    popup: PopupHandle,
}

impl ksni::Tray for GdriveTray {
    fn id(&self) -> String {
        "gdrive-sync-monitor".into()
    }

    fn title(&self) -> String {
        "Google Drive Sync Monitor".into()
    }

    fn icon_name(&self) -> String {
        "gdrive-sync-monitor".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn overlay_icon_name(&self) -> String {
        let active = self.state.core.transferring.as_ref().is_some_and(|v| !v.is_empty());
        let queued = !self.state.queue.is_empty();
        if self.state.connected && (active || queued) {
            "emblem-synchronizing".into()
        } else {
            String::new()
        }
    }

    fn tool_tip(&self) -> ToolTip {
        if !self.state.connected {
            return ToolTip {
                title: "Google Drive Sync Monitor".into(),
                description: "Rclone disconnected".into(),
                ..Default::default()
            };
        }
        let active = self.state.core.transferring.as_ref().map(|v| v.len()).unwrap_or(0);
        let speed = self.state.core.speed.unwrap_or(0.0) as u64;
        let queued = self.state.queue.len();
        let desc = if active > 0 || queued > 0 {
            format!("Syncing {} file(s) ({}/s)", active, human_bytes(speed))
        } else {
            "Google Drive active & synced (click for status)".into()
        };
        ToolTip {
            title: "Google Drive Sync Monitor".into(),
            description: desc,
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
        self.popup.send(PopupCommand::Toggle);
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
        self.popup.send(PopupCommand::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        use ksni::menu::*;
        let mut items: Vec<MenuItem<Self>> = Vec::new();
        if !self.state.connected {
            items.push(
                StandardItem {
                    label: "Status: Rclone Disconnected".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            let transfers = self.state.core.transferring.as_deref().unwrap_or(&[]);
            let speed = self.state.core.speed.unwrap_or(0.0) as u64;
            let status_lbl = if transfers.is_empty() && self.state.queue.is_empty() {
                "Status: Active & Synced".to_string()
            } else {
                format!(
                    "Status: Syncing {} active, {} queued ({}/s)",
                    transfers.len(),
                    self.state.queue.len(),
                    human_bytes(speed)
                )
            };
            items.push(
                StandardItem {
                    label: status_lbl,
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );

            if !transfers.is_empty() {
                items.push(MenuItem::Separator);
                for tr in transfers.iter().take(5) {
                    let name = tr.name.as_deref().unwrap_or("unknown");
                    let pct = tr.percentage.unwrap_or(0.0);
                    let done = human_bytes(tr.bytes.unwrap_or(0));
                    let total = human_bytes(tr.size.unwrap_or(0));
                    let eta = human_eta(tr.eta);
                    items.push(
                        StandardItem {
                            label: format!("{} ({:.0}%, {}/{}, ETA {})", name, pct, done, total, eta),
                            enabled: false,
                            ..Default::default()
                        }
                        .into(),
                    );
                }
            }

            if let Some(dc) = &self.state.vfs.disk_cache {
                items.push(MenuItem::Separator);
                items.push(
                    StandardItem {
                        label: format!(
                            "SSD Cache: {} ({} files) | Queued: {}",
                            human_bytes(dc.bytes_used.unwrap_or(0)),
                            dc.files.unwrap_or(0),
                            dc.uploads_queued.unwrap_or(0),
                        ),
                        enabled: false,
                        ..Default::default()
                    }
                    .into(),
                );
            }

            items.push(
                StandardItem {
                    label: format!(
                        "Transferred: {} | Errors: {}",
                        human_bytes(self.state.core.bytes.unwrap_or(0)),
                        self.state.core.errors.unwrap_or(0),
                    ),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Show / Hide Mini Status".into(),
                icon_name: "view-statistics".into(),
                activate: Box::new(|this: &mut Self, _| {
                    this.popup.send(PopupCommand::Toggle);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Open Google Drive Folder".into(),
                icon_name: "folder-open".into(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = Command::new("xdg-open").arg(&this.gdrive_dir).spawn();
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Refresh VFS Cache".into(),
                icon_name: "view-refresh".into(),
                activate: Box::new(|_, _| {
                    thread::spawn(|| rc_post_fire("vfs/refresh", "{\"recursive\":\"true\",\"_async\":\"true\"}"));
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: "Restart rclone Mount".into(),
                icon_name: "system-reboot".into(),
                activate: Box::new(|_, _| {
                    let _ = Command::new("systemctl")
                        .args(["--user", "restart", "rclone-gdrive.service"])
                        .spawn();
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self, _| {
                    this.popup.send(PopupCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().map(String::as_str) {
        match first {
            "--pin" => {
                offline::pin_paths(&args[1..]);
                return;
            }
            "--unpin" => {
                offline::unpin_paths(&args[1..]);
                return;
            }
            _ => {}
        }
    }

    let background = args.iter().any(|a| a == "--background");
    if try_signal_existing(background) {
        return;
    }

    let sock_path = socket_path();
    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path).ok();

    let home = env::var("HOME").unwrap_or_default();
    let gdrive_dir = format!("{}/GoogleDrive", home);
    let shared: rclone::SharedState = Arc::new(Mutex::new(SharedMonitor::default()));
    let initial_state = poll_and_update(&shared);

    let (popup_handle, rx, wake_rx) = create_popup_channel();

    if let Some(listener) = listener {
        let p = popup_handle.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let mut buf = [0u8; 32];
                if let Ok(n) = s.read(&mut buf) {
                    let msg = std::str::from_utf8(&buf[..n]).unwrap_or("");
                    match msg.trim() {
                        "toggle" => p.send(PopupCommand::Toggle),
                        "show" => p.send(PopupCommand::Show),
                        "hide" => p.send(PopupCommand::Hide),
                        "quit" => p.send(PopupCommand::Quit),
                        _ => {}
                    }
                }
            }
        });
    }

    let tray = GdriveTray {
        state: initial_state,
        icons: load_tray_icons(),
        gdrive_dir: gdrive_dir.clone(),
        popup: popup_handle.clone(),
    };
    let tray_handle = tray
        .spawn()
        .expect("Failed to register gdrive-sync-monitor StatusNotifierItem");

    // 1-second background polling thread for tray + live popup redraws
    {
        let shared_poll = shared.clone();
        let popup_poll = popup_handle.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(POLL_SEC));
            let st = poll_and_update(&shared_poll);
            tray_handle.update(|t| {
                t.state = st;
            });
            popup_poll.send(PopupCommand::Redraw);
        });
    }

    // Periodically keep pinned offline files warm inside rclone VFS cache
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(30));
        loop {
            offline::keep_pinned_alive();
            thread::sleep(Duration::from_secs(6 * 3600));
        }
    });

    run_event_loop(shared, gdrive_dir, !background, rx, wake_rx);
    let _ = std::fs::remove_file(&sock_path);
}
