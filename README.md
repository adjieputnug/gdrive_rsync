# Google Drive On-Demand Mount & Tray Monitor for Linux (`bazzite_gdrive_rsync`)

An optimized **on-demand Google Drive mount** (`rclone mount`) paired with a native **System Tray & bottom-right Mini Status Monitor** (`Google Drive Sync Monitor`) for **all Linux distributions** (Wayland & X11).

Access your entire Google Drive directly in your file manager (**Dolphin**, **Nautilus**, **Thunar**, **Nemo**, etc.) like OneDrive *Files On-Demand* — without pre-downloading your whole Drive — while keeping recently opened files and pending uploads safely cached on your local SSD, and monitoring live file transfers from the System Tray.

---

## Features

- **On-Demand Streaming + Local SSD VFS Cache (`--vfs-cache-mode full`)**
  - Browse all folders immediately in your file manager without consuming disk space for unused files.
  - Opened files are cached locally (up to `20G` / `168h`) for instant re-opening.
  - Files copied or moved into `~/GoogleDrive` are written locally first and uploaded asynchronously in the background — safe against temporary internet disconnects.
- **Crash-Safe Systemd User Service (`systemd/rclone-gdrive.service`)**
  - `TimeoutStartSec=infinity` & `StartLimitIntervalSec=0` so large pending VFS upload queues never get killed by tight systemd startup timeouts (such as the 45-second default on Fedora Atomic / Bazzite) after reboot.
  - Background directory tree pre-warming (`vfs/refresh recursive=true`) via `rclone` Remote Control (`127.0.0.1:5572`).
  - `15s` polling interval for near-realtime remote change detection.
- **Google Drive Sync Monitor (`bin/gdrive-sync-monitor`)**
  - Clean **Google Drive** icon across the System Tray, launcher, and popup header.
  - Native **System Tray** integration via `org.kde.StatusNotifierItem` (+ optional `Dbusmenu` context menu).
  - **Left-click** the tray icon to toggle a dark-themed **Mini Status Popup** anchored at the bottom-right corner:
    - Uses native Wayland `gtk-layer-shell` on supported compositors (KDE Plasma Wayland, Sway, Hyprland, etc.).
    - Automatically falls back to monitor workarea bottom-right positioning on X11 / other compositors (XFCE, Cinnamon, MATE, GNOME, etc.).
  - Displays connection status, live upload/download progress bars (`%`, speed, ETA), upload queue, SSD cache usage, indexed file count, and recent completed transfers.
  - Standalone single-file installer (`gdrive-sync-monitor-installer.sh`) with embedded icon assets.

---

## Project Structure

```text
bazzite_gdrive_rsync/
├── assets/
│   ├── google-drive.svg                 # Vector Google Drive logo
│   └── google-drive.png                 # Rendered tray & application icon (256x256 RGBA)
├── bin/
│   └── gdrive-sync-monitor              # Python 3 + GTK 3 tray & mini status monitor
├── scripts/
│   ├── build_installer.py               # Rebuilds gdrive-sync-monitor-installer.sh
│   └── verify_tray.py                   # Verifies StatusNotifierWatcher registration
├── systemd/
│   └── rclone-gdrive.service            # Optimized rclone systemd --user unit
├── gdrive-sync-monitor-installer.sh     # Standalone self-contained tray app installer
├── install.sh                           # Universal Linux installer (rclone service + tray)
├── LICENSE
└── README.md
```

---

## Requirements & Distro Packages

- **Systemd user session** (`systemctl --user`)
- **`rclone`** and **`fuse3`** (or `fuse`)
- **Python 3** with PyGObject (`Gtk 3.0`)
- **Optional (recommended for full tray menu, Wayland anchoring, and crisp multi-DPI tray icons):**
  - `gtk-layer-shell` (for native Wayland bottom-right anchoring)
  - `libdbusmenu-gtk3` / `libdbusmenu` (for tray right-click menu)
  - `python3-pillow` (for multi-size `IconPixmap` rendering)

### Install Dependencies by Distro

- **Debian / Ubuntu / Linux Mint / Pop!_OS:**
  ```bash
  sudo apt update
  sudo apt install -y rclone fuse3 python3-gi gir1.2-gtk-3.0 gir1.2-gtklayershell-0.1 gir1.2-dbusmenu-0.4 python3-pil
  ```
- **Fedora Workstation / KDE / Silverblue / Kinoite:**
  ```bash
  sudo dnf install -y rclone fuse3 python3-gobject gtk3 gtk-layer-shell libdbusmenu-gtk3 python3-pillow
  ```
- **Bazzite / Universal Blue (Atomic):**
  ```bash
  brew install rclone
  # Python GI, GTK 3, gtk-layer-shell, libdbusmenu, and Pillow are pre-installed on Bazzite KDE
  ```
- **Arch Linux / CachyOS / Manjaro / EndeavourOS:**
  ```bash
  sudo pacman -S --needed rclone fuse3 python-gobject gtk3 gtk-layer-shell libdbusmenu-glib python-pillow
  ```
- **openSUSE Tumbleweed / Leap:**
  ```bash
  sudo zypper install -y rclone fuse3 python3-gobject-Gdk typelib-1_0-Gtk-3_0 typelib-1_0-GtkLayerShell-0_1 python3-Pillow
  ```

> **GNOME note:** GNOME Shell hides legacy AppIndicator/StatusNotifier tray icons by default unless the **AppIndicator and KStatusNotifierItem Support** extension (`gnome-shell-extension-appindicator`) is enabled.

---

## Quick Installation

### Option 1: Full Setup (`rclone` systemd service + Tray Monitor)

```bash
git clone https://github.com/adjieputnug/bazzite_gdrive_rsync.git
cd bazzite_gdrive_rsync
./install.sh
```

What `./install.sh` does:
1. Installs `Google Drive Sync Monitor` (`~/.local/bin/gdrive-sync-monitor`), icons, desktop launcher, and XDG autostart (`--background`).
2. Auto-detects `rclone` and `fusermount3`/`fusermount` paths and installs `rclone-gdrive.service` to `~/.config/systemd/user/rclone-gdrive.service`.
3. Creates `~/GoogleDrive` and, on KDE Plasma, excludes it from Baloo (`balooctl6`/`balooctl`) so the indexer never crawls tens of thousands of cloud files.
4. Enables and starts `rclone-gdrive.service` automatically if a `gdrive:` remote already exists in `rclone`.

### Option 2: Standalone Tray Monitor Only

If you already have `rclone mount` running with `--rc --rc-addr 127.0.0.1:5572 --rc-no-auth`, you can run just the standalone installer:

```bash
./gdrive-sync-monitor-installer.sh
```

### Uninstall

```bash
./install.sh --uninstall
# or for the standalone tray monitor only:
./gdrive-sync-monitor-installer.sh --uninstall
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

This repository builds on and integrates the following open-source projects and specifications:

- **[rclone](https://rclone.org/)** ([GitHub](https://github.com/rclone/rclone)) — Cloud storage sync & FUSE mount engine (MIT License)
- **[Bazzite](https://bazzite.gg/)** ([Universal Blue](https://github.com/ublue-os/bazzite)) — Primary development environment (Apache-2.0 License)
- **[GTK 3](https://www.gtk.org/)** & **PyGObject** — GUI toolkit & Python GObject Introspection bindings (LGPL-2.1+)
- **[gtk-layer-shell](https://github.com/wmww/gtk-layer-shell)** — Wayland `wlr-layer-shell` library for bottom-right popup anchoring (LGPL-3.0 / MIT)
- **[libdbusmenu](https://launchpad.net/libdbusmenu)** (`Dbusmenu 0.4`) — D-Bus system tray context menu protocol (LGPL-2.1 / LGPL-3.0)
- **[Pillow](https://python-pillow.org/)** — Python Imaging Library for icon scaling & ARGB32 pixmap conversion (HPND / MIT-CMU)
- **[KDE StatusNotifierItem](https://www.freedesktop.org/wiki/Specifications/StatusNotifierItem/)** — Freedesktop / KDE Plasma system tray D-Bus protocol
- **Google Drive** logo is a trademark of Google LLC, used strictly to identify Google Drive mounts.

Repository license: [MIT License](LICENSE).
