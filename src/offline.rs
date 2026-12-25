//! OneDrive-style Files On-Demand pin/unpin & VFS cache helpers.

use crate::rclone::{human_bytes, rc_post_fire};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Deserialize)]
struct VfsMetaRange {
    #[serde(rename = "Size", default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct VfsMeta {
    #[serde(rename = "Size", default)]
    size: u64,
    #[serde(rename = "Dirty", default)]
    dirty: bool,
    #[serde(rename = "Rs", default)]
    ranges: Vec<VfsMetaRange>,
}

pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn mount_dir() -> PathBuf {
    env::var_os("GDRIVE_MOUNT")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join("GoogleDrive"))
}

fn remote_name() -> String {
    env::var("GDRIVE_REMOTE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "gdrive".to_string())
}

fn xdg_cache_home() -> PathBuf {
    env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".cache"))
}

fn xdg_data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"))
}

fn vfs_file_path(rel: &str) -> PathBuf {
    xdg_cache_home()
        .join("rclone/vfs")
        .join(remote_name())
        .join(rel)
}

fn vfs_meta_path(rel: &str) -> PathBuf {
    xdg_cache_home()
        .join("rclone/vfsMeta")
        .join(remote_name())
        .join(rel)
}

fn pinned_json_path() -> PathBuf {
    xdg_data_home().join("gdrive-sync-monitor/pinned.json")
}

fn load_pinned() -> BTreeSet<String> {
    let path = pinned_json_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return BTreeSet::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn save_pinned(set: &BTreeSet<String>) -> io::Result<()> {
    let path = pinned_json_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let vec: Vec<&str> = set.iter().map(String::as_str).collect();
    let json = serde_json::to_string_pretty(&vec).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{json}\n"))?;
    fs::rename(tmp, path)?;
    Ok(())
}

fn decode_file_arg(raw: &str) -> PathBuf {
    if let Some(stripped) = raw.strip_prefix("file://") {
        let mut bytes = Vec::with_capacity(stripped.len());
        let raw_bytes = stripped.as_bytes();
        let mut i = 0;
        while i < raw_bytes.len() {
            if raw_bytes[i] == b'%' && i + 2 < raw_bytes.len() {
                if let (Some(hi), Some(lo)) = (
                    (raw_bytes[i + 1] as char).to_digit(16),
                    (raw_bytes[i + 2] as char).to_digit(16),
                ) {
                    bytes.push(((hi << 4) | lo) as u8);
                    i += 3;
                    continue;
                }
            }
            bytes.push(raw_bytes[i]);
            i += 1;
        }
        return PathBuf::from(String::from_utf8_lossy(&bytes).into_owned());
    }
    PathBuf::from(raw)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// Resolves `raw` relative to the Google Drive mount root.
fn resolve_in_mount(raw: &str) -> Option<(PathBuf, String)> {
    let mnt = mount_dir();
    let mnt_canon = fs::canonicalize(&mnt).unwrap_or_else(|_| normalize_lexical(&mnt));
    let input = decode_file_arg(raw);
    let target_canon = fs::canonicalize(&input).unwrap_or_else(|_| normalize_lexical(&input));

    let rel_path = target_canon
        .strip_prefix(&mnt_canon)
        .or_else(|_| input.strip_prefix(&mnt))
        .ok()?;

    let rel = rel_path.to_string_lossy().trim_matches('/').to_string();
    let logical = if rel.is_empty() { mnt } else { mnt.join(&rel) };
    Some((logical, rel))
}

fn read_vfs_meta(rel: &str) -> Option<VfsMeta> {
    let raw = fs::read_to_string(vfs_meta_path(rel)).ok()?;
    serde_json::from_str::<VfsMeta>(&raw).ok()
}

pub fn is_file_cached_offline(rel: &str) -> bool {
    let Some(meta) = read_vfs_meta(rel) else {
        return false;
    };
    let Ok(fmeta) = fs::metadata(vfs_file_path(rel)) else {
        return false;
    };
    if meta.size == 0 {
        return fmeta.is_file();
    }
    let cached_sum: u64 = meta.ranges.iter().map(|r| r.size).sum();
    fmeta.len() >= meta.size && cached_sum >= meta.size
}

fn set_gio_emblem(path: &Path, emblem: &str) {
    let _ = Command::new("gio")
        .args([
            "set",
            "-t",
            "stringv",
            &path.to_string_lossy(),
            "metadata::emblems",
            emblem,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn emit_status_changed(path: &Path) {
    let s = path.to_string_lossy().into_owned();
    let _ = Command::new("gdbus")
        .args([
            "emit",
            "--session",
            "--object-path",
            "/local/gdrive/SyncMonitor",
            "--signal",
            "local.gdrive.SyncMonitor.StatusChanged",
            &s,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn notify(summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Google Drive", "-i", "gdrive-sync-monitor", summary, body])
        .status();
}

fn stream_download_file(abs: &Path) -> io::Result<u64> {
    let file = File::open(abs)?;
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    io::copy(&mut reader, &mut io::sink())
}

fn collect_entries(abs: &Path, rel: &str, files: &mut Vec<(PathBuf, String)>, dirs: &mut Vec<PathBuf>) {
    if abs.is_dir() {
        dirs.push(abs.to_path_buf());
        if let Ok(rd) = fs::read_dir(abs) {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = entry.file_name();
                let child_rel = if rel.is_empty() {
                    name.to_string_lossy().into_owned()
                } else {
                    format!("{rel}/{}", name.to_string_lossy())
                };
                collect_entries(&p, &child_rel, files, dirs);
            }
        }
    } else if abs.is_file() && !rel.is_empty() {
        files.push((abs.to_path_buf(), rel.to_string()));
    }
}

pub fn pin_paths(paths: &[String]) {
    if paths.is_empty() {
        eprintln!("Usage: gdrive-sync-monitor --pin <path>...");
        return;
    }

    let mut pinned = load_pinned();
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut resolved_targets = Vec::new();

    for raw in paths {
        let Some((abs, rel)) = resolve_in_mount(raw) else {
            eprintln!("Skipping path outside Google Drive mount: {raw}");
            continue;
        };
        if !rel.is_empty() {
            pinned.insert(rel.clone());
        }
        resolved_targets.push(abs.clone());
        collect_entries(&abs, &rel, &mut files, &mut dirs);
    }

    if let Err(e) = save_pinned(&pinned) {
        eprintln!("Failed to save pinned state: {e}");
    }

    let mut ok_files = 0usize;
    let mut total_bytes = 0u64;
    let mut errors = 0usize;

    for (abs, _rel) in &files {
        match stream_download_file(abs) {
            Ok(bytes) => {
                ok_files += 1;
                total_bytes = total_bytes.saturating_add(bytes);
                set_gio_emblem(abs, "gdrive-offline-available");
                emit_status_changed(abs);
            }
            Err(e) => {
                errors += 1;
                eprintln!("Failed to cache {}: {e}", abs.display());
            }
        }
    }

    for dir in &dirs {
        set_gio_emblem(dir, "gdrive-offline-available");
        emit_status_changed(dir);
    }
    for target in &resolved_targets {
        if let Some(parent) = target.parent() {
            emit_status_changed(parent);
        }
    }

    let body = if errors == 0 {
        format!(
            "Cached {ok_files} file(s) locally ({}).",
            human_bytes(total_bytes)
        )
    } else {
        format!(
            "Cached {ok_files} file(s) ({}), {errors} failed.",
            human_bytes(total_bytes)
        )
    };
    println!("Pin complete: {body}");
    notify("Always Keep Offline", &body);
}

pub fn unpin_paths(paths: &[String]) {
    if paths.is_empty() {
        eprintln!("Usage: gdrive-sync-monitor --unpin <path>...");
        return;
    }

    let mut pinned = load_pinned();
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut resolved_targets = Vec::new();

    for raw in paths {
        let Some((abs, rel)) = resolve_in_mount(raw) else {
            eprintln!("Skipping path outside Google Drive mount: {raw}");
            continue;
        };
        if rel.is_empty() {
            pinned.clear();
        } else {
            let prefix = format!("{rel}/");
            pinned.retain(|p| p != &rel && !p.starts_with(&prefix));
        }
        resolved_targets.push(abs.clone());
        collect_entries(&abs, &rel, &mut files, &mut dirs);
    }

    if let Err(e) = save_pinned(&pinned) {
        eprintln!("Failed to save pinned state: {e}");
    }

    let mut freed = 0usize;
    let mut skipped_dirty = 0usize;

    for (abs, rel) in &files {
        if let Some(meta) = read_vfs_meta(rel) {
            if meta.dirty {
                skipped_dirty += 1;
                eprintln!("Refusing to evict unsynced dirty file: {rel}");
                continue;
            }
        }
        let _ = fs::remove_file(vfs_file_path(rel));
        let _ = fs::remove_file(vfs_meta_path(rel));
        if let Ok(body) = serde_json::to_string(&serde_json::json!({ "file": rel })) {
            rc_post_fire("vfs/forget", &body);
        }
        set_gio_emblem(abs, "gdrive-cloud-only");
        emit_status_changed(abs);
        freed += 1;
    }

    for dir in &dirs {
        set_gio_emblem(dir, "gdrive-cloud-only");
        emit_status_changed(dir);
    }
    for target in &resolved_targets {
        if let Some(parent) = target.parent() {
            emit_status_changed(parent);
        }
    }

    let body = if skipped_dirty == 0 {
        format!("Freed local cache for {freed} file(s) (Online-only).")
    } else {
        format!(
            "Freed {freed} file(s); kept {skipped_dirty} unsynced file(s) safe locally."
        )
    };
    println!("Unpin complete: {body}");
    notify("Free Up Space (Online-only)", &body);
}

/// Touches/re-hydrates pinned paths so rclone VFS age eviction does not drop them.
pub fn keep_pinned_alive() {
    let pinned = load_pinned();
    if pinned.is_empty() {
        return;
    }
    let mnt = mount_dir();
    if !mnt.exists() {
        return;
    }

    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for rel in &pinned {
        let abs = mnt.join(rel);
        if abs.exists() {
            collect_entries(&abs, rel, &mut files, &mut dirs);
        }
    }

    let mut buf = [0u8; 1];
    for (abs, rel) in files {
        if is_file_cached_offline(&rel) {
            if let Ok(mut f) = File::open(&abs) {
                let _ = f.read(&mut buf);
            }
        } else if stream_download_file(&abs).is_ok() {
            set_gio_emblem(&abs, "gdrive-offline-available");
            emit_status_changed(&abs);
        }
    }
}
