#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_PATH="$HOME/.local/bin/gdrive-sync-monitor"
APP_DESKTOP="$HOME/.local/share/applications/gdrive-sync-monitor.desktop"
AUTOSTART_DESKTOP="$HOME/.config/autostart/gdrive-sync-monitor.desktop"
ICON_DIR="$HOME/.local/share/icons"
SERVICE_SRC="$SCRIPT_DIR/systemd/rclone-gdrive.service"
SERVICE_DST="$HOME/.config/systemd/user/rclone-gdrive.service"
MOUNT_DIR="$HOME/GoogleDrive"

stop_monitor() {
    systemctl --user stop gdrive-sync-monitor.service >/dev/null 2>&1 || true
    systemctl --user reset-failed gdrive-sync-monitor.service >/dev/null 2>&1 || true
    pkill -f "^$BIN_PATH" >/dev/null 2>&1 || true
}

if [[ "${1:-}" == "--uninstall" ]]; then
    echo "Stopping and disabling rclone-gdrive.service..."
    systemctl --user disable --now rclone-gdrive.service >/dev/null 2>&1 || true
    rm -f "$SERVICE_DST"
    systemctl --user daemon-reload >/dev/null 2>&1 || true

    echo "Removing Google Drive Sync Monitor & integrations..."
    stop_monitor
    rm -f "$BIN_PATH" "$APP_DESKTOP" "$AUTOSTART_DESKTOP" \
          "$HOME/.local/share/kio/servicemenus/gdrive-offline.desktop" \
          "$HOME/.local/lib/qt6/plugins/kf6/overlayicon/gdrive_overlay.so" \
          "$HOME/.config/plasma-workspace/env/gdrive-qt6-plugins.sh" \
          "$HOME/.local/share/nemo/actions/gdrive-pin.nemo_action" \
          "$HOME/.local/share/nemo/actions/gdrive-unpin.nemo_action" \
          "$HOME/.local/share/nautilus/scripts/Google Drive - Keep Offline" \
          "$HOME/.local/share/nautilus/scripts/Google Drive - Free Up Space"
    rm -f "$ICON_DIR/gdrive-sync-monitor.png" \
          "$ICON_DIR/hicolor/"*/apps/gdrive-sync-monitor.png \
          "$ICON_DIR/hicolor/scalable/apps/gdrive-sync-monitor.svg" \
          "$ICON_DIR/hicolor/scalable/emblems/gdrive-cloud-only.svg" \
          "$ICON_DIR/hicolor/scalable/emblems/gdrive-offline-available.svg" \
          "$ICON_DIR/rsync-gdrive.png" \
          "$ICON_DIR/hicolor/"*/apps/rsync-gdrive.png
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t "$ICON_DIR/hicolor" >/dev/null 2>&1 || true
    fi
    if command -v kbuildsycoca6 >/dev/null 2>&1; then
        kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
    fi
    echo "Uninstall complete."
    echo "Note: $MOUNT_DIR and ~/.config/rclone/rclone.conf were left untouched."
    exit 0
fi

# 1. Check Rust toolchain (cargo)
CARGO_BIN="$(command -v cargo || true)"
for candidate in "$HOME/.cargo/bin/cargo" /home/linuxbrew/.linuxbrew/bin/cargo /usr/bin/cargo; do
    if [[ -z "$CARGO_BIN" && -x "$candidate" ]]; then
        CARGO_BIN="$candidate"
    fi
done
if [[ -z "$CARGO_BIN" ]]; then
    echo "ERROR: 'cargo' (Rust toolchain) was not found."
    echo "Install Rust via https://rustup.rs or your distribution's package manager:"
    echo "  - curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi

# 2. Build pure-Rust gdrive-sync-monitor release binary
echo "Building Rust gdrive-sync-monitor..."
"$CARGO_BIN" build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"

# 3. Install binary, Google Drive icons, emblems, launcher, and autostart
stop_monitor
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.config/autostart" \
         "$ICON_DIR/hicolor/256x256/apps" "$ICON_DIR/hicolor/scalable/apps" \
         "$ICON_DIR/hicolor/scalable/emblems"

install -m 755 "$SCRIPT_DIR/target/release/gdrive-sync-monitor" "$BIN_PATH"
install -m 644 "$SCRIPT_DIR/assets/google-drive.png" "$ICON_DIR/gdrive-sync-monitor.png"
install -m 644 "$SCRIPT_DIR/assets/google-drive.png" "$ICON_DIR/hicolor/256x256/apps/gdrive-sync-monitor.png"
install -m 644 "$SCRIPT_DIR/assets/google-drive.svg" "$ICON_DIR/hicolor/scalable/apps/gdrive-sync-monitor.svg"
install -m 644 "$SCRIPT_DIR/assets/emblems/gdrive-cloud-only.svg" "$ICON_DIR/hicolor/scalable/emblems/gdrive-cloud-only.svg"
install -m 644 "$SCRIPT_DIR/assets/emblems/gdrive-offline-available.svg" "$ICON_DIR/hicolor/scalable/emblems/gdrive-offline-available.svg"
rm -f "$ICON_DIR/rsync-gdrive.png" "$ICON_DIR/hicolor/"*/apps/rsync-gdrive.png

# 3b. Install file manager context menus (Dolphin, Nemo, Nautilus)
if command -v dolphin >/dev/null 2>&1 || [[ -d "$HOME/.local/share/kio" ]]; then
    mkdir -p "$HOME/.local/share/kio/servicemenus"
    sed "s|gdrive-sync-monitor|$BIN_PATH|g" \
        "$SCRIPT_DIR/filemanagers/dolphin/gdrive-offline.desktop" \
        > "$HOME/.local/share/kio/servicemenus/gdrive-offline.desktop"
    chmod 644 "$HOME/.local/share/kio/servicemenus/gdrive-offline.desktop"
fi
if command -v nemo >/dev/null 2>&1 || [[ -d "$HOME/.local/share/nemo" ]]; then
    mkdir -p "$HOME/.local/share/nemo/actions"
    sed "s|gdrive-sync-monitor|$BIN_PATH|g" \
        "$SCRIPT_DIR/filemanagers/nemo/gdrive-pin.nemo_action" \
        > "$HOME/.local/share/nemo/actions/gdrive-pin.nemo_action"
    sed "s|gdrive-sync-monitor|$BIN_PATH|g" \
        "$SCRIPT_DIR/filemanagers/nemo/gdrive-unpin.nemo_action" \
        > "$HOME/.local/share/nemo/actions/gdrive-unpin.nemo_action"
fi
if command -v nautilus >/dev/null 2>&1 || [[ -d "$HOME/.local/share/nautilus" ]]; then
    mkdir -p "$HOME/.local/share/nautilus/scripts"
    sed "s|gdrive-sync-monitor|$BIN_PATH|g" \
        "$SCRIPT_DIR/filemanagers/nautilus/Google Drive - Keep Offline" \
        > "$HOME/.local/share/nautilus/scripts/Google Drive - Keep Offline"
    sed "s|gdrive-sync-monitor|$BIN_PATH|g" \
        "$SCRIPT_DIR/filemanagers/nautilus/Google Drive - Free Up Space" \
        > "$HOME/.local/share/nautilus/scripts/Google Drive - Free Up Space"
    chmod 755 "$HOME/.local/share/nautilus/scripts/Google Drive - Keep Offline" \
              "$HOME/.local/share/nautilus/scripts/Google Drive - Free Up Space"
fi

# 3c. Build & install KDE Dolphin KF6 KOverlayIconPlugin (user-local, no sudo)
install_dolphin_overlay() {
    local plugin_src="$SCRIPT_DIR/plugins/dolphin-overlay"
    local plugin_dst_dir="$HOME/.local/lib/qt6/plugins/kf6/overlayicon"
    local plasma_env="$HOME/.config/plasma-workspace/env/gdrive-qt6-plugins.sh"
    local tmp_build
    tmp_build="$(mktemp -d)"

    local built_so=""
    if command -v cmake >/dev/null 2>&1; then
        echo "Building Dolphin KF6 overlay plugin natively..."
        if cmake -S "$plugin_src" -B "$tmp_build" -DCMAKE_BUILD_TYPE=Release >/dev/null 2>&1 \
           && cmake --build "$tmp_build" -j"$(nproc)" >/dev/null 2>&1; then
            built_so="$(find "$tmp_build" -name 'gdrive_overlay.so' -type f | head -n1 || true)"
        fi
    fi

    if [[ -z "$built_so" ]] && command -v podman >/dev/null 2>&1 && [[ -r /etc/os-release ]]; then
        local os_id ver_id image
        os_id="$(. /etc/os-release && echo "${ID:-}")"
        ver_id="$(. /etc/os-release && echo "${VERSION_ID:-}")"
        if [[ "$os_id" == "bazzite" || "$os_id" == "fedora" || "$os_id" == "kinoite" || "$os_id" == "silverblue" ]]; then
            image="registry.fedoraproject.org/fedora:${ver_id:-latest}"
            echo "Building Dolphin KF6 overlay plugin inside $image container..."
            if podman run --rm --security-opt label=disable \
                -v "$plugin_src:/src:ro" -v "$tmp_build:/build:rw" \
                "$image" bash -c '
                    set -e
                    dnf -y install -q --setopt=install_weak_deps=False \
                        cmake gcc-c++ extra-cmake-modules kf6-kio-devel kf6-kcoreaddons-devel qt6-qtbase-devel
                    cmake -S /src -B /build -DCMAKE_BUILD_TYPE=Release
                    cmake --build /build -j"$(nproc)"
                '; then
                built_so="$(find "$tmp_build" -name 'gdrive_overlay.so' -type f | head -n1 || true)"
            fi
        fi
    fi

    if [[ -n "$built_so" && -f "$built_so" ]]; then
        mkdir -p "$plugin_dst_dir" "$HOME/.config/plasma-workspace/env"
        install -m 755 "$built_so" "$plugin_dst_dir/gdrive_overlay.so"
        cat > "$plasma_env" <<'ENVEOF'
export QT_PLUGIN_PATH="$HOME/.local/lib/qt6/plugins${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"
export PATH="$HOME/.local/bin:$PATH"
ENVEOF
        chmod 644 "$plasma_env"
        if command -v dbus-update-activation-environment >/dev/null 2>&1; then
            local merged_qt="$HOME/.local/lib/qt6/plugins${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"
            dbus-update-activation-environment --systemd "QT_PLUGIN_PATH=$merged_qt" >/dev/null 2>&1 || true
        fi
        echo "Installed Dolphin overlay plugin to: $plugin_dst_dir/gdrive_overlay.so"
    else
        echo "NOTE: Skipped Dolphin overlay plugin build (install cmake + KF6 development headers or podman)."
    fi
    rm -rf "$tmp_build"
}

if command -v dolphin >/dev/null 2>&1; then
    install_dolphin_overlay
fi

if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi

cat > "$APP_DESKTOP" <<EOF
[Desktop Entry]
Name=Google Drive Sync Monitor
Comment=Monitor Google Drive (rclone) sync and transfer progress
Exec=$BIN_PATH
Icon=$ICON_DIR/hicolor/256x256/apps/gdrive-sync-monitor.png
Terminal=false
Type=Application
Categories=Utility;FileTools;
EOF

cat > "$AUTOSTART_DESKTOP" <<EOF
[Desktop Entry]
Name=Google Drive Sync Monitor
Comment=Monitor Google Drive (rclone) sync and transfer progress
Exec=$BIN_PATH --background
Icon=$ICON_DIR/hicolor/256x256/apps/gdrive-sync-monitor.png
Terminal=false
Type=Application
Categories=Utility;FileTools;
X-KDE-autostart-after=panel
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$ICON_DIR/hicolor" >/dev/null 2>&1 || true
fi

# 4. Launch Google Drive Sync Monitor
echo "Starting Google Drive Sync Monitor..."
if command -v systemd-run >/dev/null 2>&1 && systemd-run --user --collect --unit=gdrive-sync-monitor "$BIN_PATH" >/dev/null 2>&1; then
    true
else
    nohup "$BIN_PATH" >/dev/null 2>&1 &
fi

# 5. Detect rclone & fusermount3/fusermount across distros
RCLONE_BIN="$(command -v rclone || true)"
for candidate in /home/linuxbrew/.linuxbrew/bin/rclone /usr/local/bin/rclone /usr/bin/rclone; do
    if [[ -z "$RCLONE_BIN" && -x "$candidate" ]]; then
        RCLONE_BIN="$candidate"
    fi
done
if [[ -z "$RCLONE_BIN" ]]; then
    echo ""
    echo "WARNING: 'rclone' is not installed yet (tray monitor installed, mount service skipped)."
    echo "Install rclone + fuse3 using your distribution's package manager:"
    echo "  - Debian / Ubuntu / Mint : sudo apt install rclone fuse3"
    echo "  - Fedora / RHEL          : sudo dnf install rclone fuse3"
    echo "  - Bazzite / Kinoite      : brew install rclone"
    echo "  - Arch / Manjaro         : sudo pacman -S rclone fuse3"
    echo "  - openSUSE               : sudo zypper install rclone fuse3"
    exit 0
fi

FUSERMOUNT_BIN="$(command -v fusermount3 || command -v fusermount || true)"
if [[ -z "$FUSERMOUNT_BIN" ]]; then
    echo ""
    echo "WARNING: 'fusermount3' (or 'fusermount') was not found."
    echo "Please install the 'fuse3' (or 'fuse') package, then re-run ./install.sh."
    exit 0
fi

# 6. Install systemd user service & prepare mountpoint
mkdir -p "$HOME/.config/systemd/user" "$MOUNT_DIR"
sed -e "s|/usr/bin/rclone|$RCLONE_BIN|g" \
    -e "s|/usr/bin/fusermount3|$FUSERMOUNT_BIN|g" \
    "$SERVICE_SRC" > "$SERVICE_DST"
systemctl --user daemon-reload

# 7. Exclude ~/GoogleDrive from KDE Baloo file indexer (if KDE Baloo is installed)
for baloo_cmd in balooctl6 balooctl; do
    if command -v "$baloo_cmd" >/dev/null 2>&1; then
        "$baloo_cmd" config add excludeFolders "$MOUNT_DIR" >/dev/null 2>&1 || true
        break
    fi
done

# 8. Enable & start mount service if 'gdrive:' remote already exists
if "$RCLONE_BIN" listremotes 2>/dev/null | grep -qx 'gdrive:'; then
    echo "Remote 'gdrive:' found. Enabling and starting rclone-gdrive.service..."
    systemctl --user enable --now rclone-gdrive.service
    echo "Done! Google Drive is mounted at $MOUNT_DIR and the tray monitor is running."
else
    echo ""
    echo "Service installed to: $SERVICE_DST"
    echo "Next step: configure your 'gdrive:' remote in rclone (recommended with your own Google Cloud OAuth Client ID):"
    echo "  $RCLONE_BIN config"
    echo "Then enable and start the mount service:"
    echo "  systemctl --user enable --now rclone-gdrive.service"
fi
