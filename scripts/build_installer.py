#!/usr/bin/env python3
"""Build a self-contained single-file installer for Google Drive Sync Monitor."""
import base64
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN_SRC = ROOT / "bin" / "gdrive-sync-monitor"
PNG_SRC = ROOT / "assets" / "google-drive.png"
OUT_PATH = ROOT / "gdrive-sync-monitor-installer.sh"

py_code = BIN_SRC.read_text(encoding="utf-8")
png_b64 = base64.b64encode(PNG_SRC.read_bytes()).decode("ascii")
png_b64_wrapped = "\n".join(png_b64[i : i + 76] for i in range(0, len(png_b64), 76))

assert "EOF_GDRIVE_MONITOR_PY" not in py_code

script = f"""#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="$HOME/.local/bin/gdrive-sync-monitor"
APP_DESKTOP="$HOME/.local/share/applications/gdrive-sync-monitor.desktop"
AUTOSTART_DESKTOP="$HOME/.config/autostart/gdrive-sync-monitor.desktop"
ICON_DIR="$HOME/.local/share/icons"

stop_existing() {{
    systemctl --user stop gdrive-sync-monitor.service >/dev/null 2>&1 || true
    systemctl --user reset-failed gdrive-sync-monitor.service >/dev/null 2>&1 || true
    pkill -f "^(python3 )?$BIN_PATH" >/dev/null 2>&1 || true
}}

if [[ "${{1:-}}" == "--uninstall" ]]; then
    echo "Removing Google Drive Sync Monitor..."
    stop_existing
    rm -f "$BIN_PATH" "$APP_DESKTOP" "$AUTOSTART_DESKTOP"
    rm -f "$ICON_DIR/gdrive-sync-monitor.png" "$ICON_DIR/hicolor/"*/apps/gdrive-sync-monitor.png
    rm -f "$ICON_DIR/rsync-gdrive.png" "$ICON_DIR/hicolor/"*/apps/rsync-gdrive.png
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
    fi
    echo "Uninstall complete."
    exit 0
fi

echo "Checking Python & GTK 3 dependencies..."
python3 - <<'EOF_CHECK'
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gtk, Gdk, GdkPixbuf  # noqa: F401
for opt_ns, opt_ver in (("GtkLayerShell", "0.1"), ("Dbusmenu", "0.4")):
    try:
        gi.require_version(opt_ns, opt_ver)
    except Exception:
        print(f"Note: optional GI typelib {{opt_ns}}-{{opt_ver}} not found; using fallback mode.")
try:
    from PIL import Image  # noqa: F401
except Exception:
    print("Note: optional python3-pillow not found; using theme icon path fallback.")
EOF_CHECK

stop_existing

mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.config/autostart" "$ICON_DIR"

echo "Installing Google Drive icon..."
python3 - <<'EOF_ICON'
import base64
import io
import os

b64_data = \"\"\"
{png_b64_wrapped}
\"\"\"
raw = base64.b64decode(b64_data.strip())
icon_dir = os.path.join(os.path.expanduser("~"), ".local/share/icons")

try:
    from PIL import Image
    im = Image.open(io.BytesIO(raw)).convert("RGBA")
    resize_fn = lambda sz, dst: im.resize((sz, sz), Image.Resampling.LANCZOS).save(dst, format="PNG")
except Exception:
    import gi
    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf
    loader = GdkPixbuf.PixbufLoader.new_with_type("png")
    loader.write(raw)
    loader.close()
    pix = loader.get_pixbuf()
    resize_fn = lambda sz, dst: pix.scale_simple(sz, sz, GdkPixbuf.InterpType.BILINEAR).savev(dst, "png", [], [])

targets = [
    (256, os.path.join(icon_dir, "gdrive-sync-monitor.png")),
    (256, os.path.join(icon_dir, "hicolor/256x256/apps/gdrive-sync-monitor.png")),
    (128, os.path.join(icon_dir, "hicolor/128x128/apps/gdrive-sync-monitor.png")),
    (64, os.path.join(icon_dir, "hicolor/64x64/apps/gdrive-sync-monitor.png")),
    (48, os.path.join(icon_dir, "hicolor/48x48/apps/gdrive-sync-monitor.png")),
    (32, os.path.join(icon_dir, "hicolor/32x32/apps/gdrive-sync-monitor.png")),
    (24, os.path.join(icon_dir, "hicolor/24x24/apps/gdrive-sync-monitor.png")),
]
for sz, dst in targets:
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    resize_fn(sz, dst)
EOF_ICON

echo "Installing monitor application to $BIN_PATH..."
cat > "$BIN_PATH" <<'EOF_GDRIVE_MONITOR_PY'
{py_code.rstrip()}
EOF_GDRIVE_MONITOR_PY
chmod +x "$BIN_PATH"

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

echo "Starting Google Drive Sync Monitor..."
if command -v systemd-run >/dev/null 2>&1 && systemd-run --user --collect --unit=gdrive-sync-monitor "$BIN_PATH" >/dev/null 2>&1; then
    true
else
    nohup "$BIN_PATH" >/dev/null 2>&1 &
fi

echo ""
echo "Google Drive Sync Monitor installation complete!"
echo " - Binary    : $BIN_PATH"
echo " - Launcher  : $APP_DESKTOP"
echo " - Autostart : $AUTOSTART_DESKTOP"
echo " - Uninstall : $0 --uninstall"
"""

OUT_PATH.write_text(script, encoding="utf-8")
os.chmod(OUT_PATH, 0o755)
print(f"Installer built: {OUT_PATH} ({OUT_PATH.stat().st_size} bytes)")
