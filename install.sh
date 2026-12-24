#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SERVICE_SRC="$SCRIPT_DIR/systemd/rclone-gdrive.service"
SERVICE_DST="$HOME/.config/systemd/user/rclone-gdrive.service"
MOUNT_DIR="$HOME/GoogleDrive"

if [[ "${1:-}" == "--uninstall" ]]; then
    echo "Stopping and disabling rclone-gdrive.service..."
    systemctl --user disable --now rclone-gdrive.service >/dev/null 2>&1 || true
    rm -f "$SERVICE_DST"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    "$SCRIPT_DIR/gdrive-sync-monitor-installer.sh" --uninstall
    echo "Note: $HOME/GoogleDrive and ~/.config/rclone/rclone.conf were left untouched."
    exit 0
fi

# 1. Build (if Cargo present) and install Google Drive Sync Monitor tray app
"$SCRIPT_DIR/gdrive-sync-monitor-installer.sh"
if [[ -f "$SCRIPT_DIR/Cargo.toml" ]] && command -v cargo >/dev/null 2>&1; then
    echo "Building Rust gdrive-sync-monitor..."
    cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
    install -m 755 "$SCRIPT_DIR/target/release/gdrive-sync-monitor" "$HOME/.local/bin/gdrive-sync-monitor"
fi

# 2. Detect rclone binary across standard and Homebrew paths
RCLONE_BIN="$(command -v rclone || true)"
for candidate in /home/linuxbrew/.linuxbrew/bin/rclone /usr/local/bin/rclone /usr/bin/rclone; do
    if [[ -z "$RCLONE_BIN" && -x "$candidate" ]]; then
        RCLONE_BIN="$candidate"
    fi
done
if [[ -z "$RCLONE_BIN" ]]; then
    echo ""
    echo "ERROR: 'rclone' is not installed."
    echo "Install it using your distribution's package manager:"
    echo "  - Debian / Ubuntu / Mint : sudo apt install rclone fuse3"
    echo "  - Fedora / RHEL          : sudo dnf install rclone fuse3"
    echo "  - Bazzite / Kinoite      : brew install rclone"
    echo "  - Arch / Manjaro         : sudo pacman -S rclone fuse3"
    echo "  - openSUSE               : sudo zypper install rclone fuse3"
    exit 1
fi

# 3. Detect fusermount3 / fusermount for FUSE unmount
FUSERMOUNT_BIN="$(command -v fusermount3 || command -v fusermount || true)"
if [[ -z "$FUSERMOUNT_BIN" ]]; then
    echo ""
    echo "ERROR: 'fusermount3' (or 'fusermount') was not found."
    echo "Please install the 'fuse3' (or 'fuse') package for your distribution."
    exit 1
fi

# 4. Install systemd user service & prepare mountpoint
mkdir -p "$HOME/.config/systemd/user" "$MOUNT_DIR"
sed -e "s|/usr/bin/rclone|$RCLONE_BIN|g" \
    -e "s|/usr/bin/fusermount3|$FUSERMOUNT_BIN|g" \
    "$SERVICE_SRC" > "$SERVICE_DST"
systemctl --user daemon-reload

# 5. Exclude ~/GoogleDrive from KDE Baloo file indexer (if KDE Baloo is installed)
for baloo_cmd in balooctl6 balooctl; do
    if command -v "$baloo_cmd" >/dev/null 2>&1; then
        "$baloo_cmd" config add excludeFolders "$MOUNT_DIR" >/dev/null 2>&1 || true
        break
    fi
done

# 6. Enable & start service if 'gdrive:' remote already exists
if "$RCLONE_BIN" listremotes 2>/dev/null | grep -qx 'gdrive:'; then
    echo "Remote 'gdrive:' found. Enabling and starting rclone-gdrive.service..."
    systemctl --user enable --now rclone-gdrive.service
    echo "Done! Your Google Drive is mounted at: $MOUNT_DIR"
else
    echo ""
    echo "Service installed to: $SERVICE_DST"
    echo "Next step: configure your 'gdrive:' remote in rclone (recommended with your own Google Cloud OAuth Client ID):"
    echo "  $RCLONE_BIN config"
    echo "Then enable and start the mount service:"
    echo "  systemctl --user enable --now rclone-gdrive.service"
fi
