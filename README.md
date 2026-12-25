# Google Drive On-Demand Mount & Rust Tray Monitor for Linux (`gdrive_rsync`)

An optimized **on-demand Google Drive mount** (`rclone mount`) paired with a lightweight, **100% pure-Rust System Tray & bottom-right Mini Status Monitor** (`gdrive-sync-monitor`) for **all Linux distributions** (Wayland & X11).

Access your entire Google Drive directly in your file manager (**Dolphin**, **Nautilus**, **Thunar**, **Nemo**, etc.) like OneDrive *Files On-Demand* — without pre-downloading your whole Drive — while keeping recently opened files and pending uploads safely cached on your local SSD, and monitoring live file transfers from the System Tray.

---

## Features

- **On-Demand Streaming + Local SSD VFS Cache (`--vfs-cache-mode full`)**
  - Browse all folders immediately in your file manager without consuming disk space for unused files.
  - Opened files are cached locally (up to `20G` / `168h`) for instant re-opening.
  - Files copied or moved into `~/GoogleDrive` are written locally first and uploaded asynchronously in the background — safe against temporary internet disconnects.
- **Memory-Tuned & Crash-Safe Systemd User Service (`systemd/rclone-gdrive.service`)**
  - `GOGC=25` & `GOMEMLIMIT=100MiB` to keep `rclone` memory usage compact during large transfers.
  - `TimeoutStartSec=infinity` & `StartLimitIntervalSec=0` so large pending VFS upload queues never get killed by tight systemd startup timeouts (such as the 45-second default on Fedora Atomic / Bazzite) after reboot.
  - Background directory tree pre-warming (`vfs/refresh recursive=true`) via `rclone` Remote Control (`127.0.0.1:5572`).
  - `15s` polling interval for near-realtime remote change detection.
- **Pure-Rust Google Drive Sync Monitor (`src/`)**
  - Zero runtime dependencies on Python, GTK C headers, or PyGObject — compiles to a single fast native binary.
  - Clean **Google Drive** icon across the System Tray, launcher, and popup header.
  - Native **System Tray** integration (`org.kde.StatusNotifierItem` via `ksni`) with live tooltip, syncing badge overlay, and full right-click menu (*Show / Hide Mini Status*, *Open Google Drive Folder*, *Refresh VFS Cache*, *Restart rclone Mount*, *Quit*).
  - **Left-click** the tray icon to toggle a dark-themed **Mini Status Popup** anchored at the bottom-right corner:
    - Native **Wayland** `zwlr_layer_shell_v1` anchoring (KDE Plasma Wayland, Sway, Hyprland) with automatic `xdg_toplevel` fallback (GNOME Wayland).
    - Native **X11** (`x11rb`) borderless utility popup positioned at the bottom-right of `_NET_WORKAREA` (XFCE, Cinnamon, MATE, KDE X11, i3).
  - Displays connection status, live upload/download progress bars (`%`, transferred/size, speed, ETA), upload queue (`vfs/queue`), SSD cache usage, indexed file count, and the last 8 completed transfers with mouse-wheel scrolling.
  - Single-instance Unix socket (`$XDG_RUNTIME_DIR/gdrive-sync-monitor.sock`) + `--background` autostart flag.

---

## Project Structure

```text
gdrive_rsync/
├── assets/
│   ├── google-drive.svg                 # Vector Google Drive logo
│   └── google-drive.png                 # Tray & application icon (256x256 RGBA)
├── src/
│   ├── main.rs                          # Single-instance socket, ksni tray, 1s poll loop
│   ├── popup.rs                         # Pure-Rust Wayland (layer-shell/xdg) & X11 popup
│   ├── rclone.rs                        # rclone RC API client & completed history tracker
│   └── render.rs                        # tiny-skia + ab_glyph UI & progress bar renderer
├── systemd/
│   └── rclone-gdrive.service            # Optimized & memory-tuned rclone systemd --user unit
├── Cargo.toml                           # Rust crate manifest
├── install.sh                           # Pure-Bash + Cargo universal Linux installer
├── LICENSE
└── README.md
```

---

## Requirements & Distro Packages

- **Systemd user session** (`systemctl --user`)
- **`rclone`** and **`fuse3`** (or `fuse`)
- **Rust toolchain (`cargo`)** to build from source (no `-devel` C libraries required)
- **System sans-serif font** (`fontconfig` / Noto Sans / DejaVu Sans / Liberation Sans — pre-installed on nearly all Linux desktops)

### Install `rclone` & `fuse3` by Distro

- **Debian / Ubuntu / Linux Mint / Pop!_OS:**
  ```bash
  sudo apt update && sudo apt install -y rclone fuse3 cargo
  ```
- **Fedora Workstation / KDE / Silverblue / Kinoite:**
  ```bash
  sudo dnf install -y rclone fuse3 cargo
  ```
- **Bazzite / Universal Blue (Atomic):**
  ```bash
  brew install rclone rust
  ```
- **Arch Linux / CachyOS / Manjaro / EndeavourOS:**
  ```bash
  sudo pacman -S --needed rclone fuse3 rust
  ```
- **openSUSE Tumbleweed / Leap:**
  ```bash
  sudo zypper install -y rclone fuse3 cargo
  ```

*(Or install Rust on any distro via [rustup.rs](https://rustup.rs/).)*

> **GNOME note:** GNOME Shell hides StatusNotifier tray icons by default unless the **AppIndicator and KStatusNotifierItem Support** extension (`gnome-shell-extension-appindicator`) is enabled.

---

## Quick Installation

```bash
git clone https://github.com/adjieputnug/gdrive_rsync.git
cd gdrive_rsync
./install.sh
```

What `./install.sh` does:
1. Builds `gdrive-sync-monitor` in release mode via `cargo build --release`.
2. Installs `~/.local/bin/gdrive-sync-monitor`, Google Drive icons, desktop launcher, and XDG autostart (`--background`), and starts the tray monitor.
3. Auto-detects `rclone` and `fusermount3`/`fusermount` paths and installs `rclone-gdrive.service` to `~/.config/systemd/user/rclone-gdrive.service`.
4. Creates `~/GoogleDrive` and, on KDE Plasma, excludes it from Baloo (`balooctl6`/`balooctl`) so the indexer never crawls tens of thousands of cloud files.
5. Enables and starts `rclone-gdrive.service` automatically if a `gdrive:` remote already exists in `rclone`.

### Uninstall

```bash
./install.sh --uninstall
```

*(Your `~/GoogleDrive` folder and `~/.config/rclone/rclone.conf` are never deleted during uninstall.)*

---

## Configuring `rclone` with Your Own Google Cloud Client ID (Strongly Recommended)

Rclone's built-in shared Google Drive `client_id` shares API quota globally (often causing `Error 403: Quota exceeded` slowdowns/freezes) and is being retired during 2026. Creating your own free personal OAuth Client ID takes ~5 minutes and makes browsing & file opening significantly faster:

1. Go to [Google Cloud Console](https://console.cloud.google.com/) and create a project.
2. Open **APIs & Services → Library**, search for **Google Drive API**, and click **Enable**.
3. Open **Google Auth Platform → Branding**, fill in App name, Support email, and Developer email (to unlock **Publish app**, fill placeholder URLs such as `https://example.com` and add `example.com` under *Authorized domains*, then click **Save**).
4. Open **Audience**, click **Publish app → Confirm** *(or add your Gmail under **Test users** if you prefer keeping it in Testing mode)*.
5. Open **Clients → Create client → Desktop app**, and copy your **Client ID** and **Client Secret**.
6. Configure `rclone` with a remote named `gdrive`:
   ```bash
   rclone config
   ```
   Choose `n` (New remote), name it `gdrive`, select `drive` (Google Drive), paste your `client_id` and `client_secret`, choose `drive` (full access), and authorize once in your browser.
7. Enable and start the service:
   ```bash
   systemctl --user enable --now rclone-gdrive.service
   ```

---

## File Manager Performance Tip

To prevent file managers (such as KDE Dolphin) from downloading files inside every subfolder just to render folder preview thumbnails, consider disabling **Folders / Directory** thumbnails in your file manager's preview settings.

---

## Credits, Upstream Sources & Licenses

This repository builds on and integrates the following open-source projects and crates:

- **[rclone](https://rclone.org/)** ([GitHub](https://github.com/rclone/rclone)) — Cloud storage sync & FUSE mount engine (MIT License)
- **[ksni](https://github.com/iovxw/ksni)** — Rust `StatusNotifierItem` / `Dbusmenu` system tray crate (Apache-2.0)
- **[tiny-skia](https://github.com/linebender/tiny-skia)** — Pure-Rust 2D CPU graphics rasterizer (BSD-3-Clause)
- **[ab_glyph](https://github.com/alexheretic/ab-glyph)** — Pure-Rust OpenType/TrueType font rasterizer (Apache-2.0)
- **[wayland-client](https://github.com/Smithay/wayland-rs)** & **wayland-protocols / wayland-protocols-wlr** — Pure-Rust Wayland & `wlr-layer-shell` client bindings (MIT)
- **[x11rb](https://github.com/psychon/x11rb)** — Pure-Rust X11 protocol bindings (MIT / Apache-2.0)
- **[rustix](https://github.com/bytecodealliance/rustix)**, **[serde / serde_json](https://serde.rs/)**, **[png](https://github.com/image-rs/image-png)** — Syscall, JSON, and PNG decoding crates (MIT / Apache-2.0)
- **[KDE StatusNotifierItem](https://www.freedesktop.org/wiki/Specifications/StatusNotifierItem/)** — Freedesktop / KDE Plasma system tray D-Bus protocol
- **Google Drive** logo is a trademark of Google LLC, used strictly to identify Google Drive mounts.

Repository license: [MIT License](LICENSE).
