#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="$HOME/.local/bin/gdrive-sync-monitor"
APP_DESKTOP="$HOME/.local/share/applications/gdrive-sync-monitor.desktop"
AUTOSTART_DESKTOP="$HOME/.config/autostart/gdrive-sync-monitor.desktop"
ICON_DIR="$HOME/.local/share/icons"

stop_existing() {
    systemctl --user stop gdrive-sync-monitor.service >/dev/null 2>&1 || true
    systemctl --user reset-failed gdrive-sync-monitor.service >/dev/null 2>&1 || true
    pkill -f "^(python3 )?$BIN_PATH" >/dev/null 2>&1 || true
}

if [[ "${1:-}" == "--uninstall" ]]; then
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
        print(f"Note: optional GI typelib {opt_ns}-{opt_ver} not found; using fallback mode.")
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

b64_data = """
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
AAAASUVORK5CYII=
"""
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
#!/usr/bin/env python3
"""Google Drive Sync Monitor - Cross-distro System Tray + bottom-right Mini Status popup."""
import json
import os
import sys
import threading
import time
import urllib.request
from collections import OrderedDict

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Gtk, Pango  # noqa: E402

try:
    gi.require_version("GtkLayerShell", "0.1")
    from gi.repository import GtkLayerShell  # type: ignore
except Exception:  # noqa: BLE001
    GtkLayerShell = None

try:
    gi.require_version("Dbusmenu", "0.4")
    from gi.repository import Dbusmenu  # type: ignore
except Exception:  # noqa: BLE001
    Dbusmenu = None

try:
    from PIL import Image  # type: ignore
except Exception:  # noqa: BLE001
    Image = None

HOME = os.path.expanduser("~")
RC = "http://127.0.0.1:5572"
GDRIVE_DIR = os.path.join(HOME, "GoogleDrive")
ICON_DIR = os.path.join(HOME, ".local/share/icons")
ICON_NAME = "gdrive-sync-monitor"
ICON_PNG = os.path.join(ICON_DIR, "hicolor/48x48/apps/gdrive-sync-monitor.png")
ICON_BASE_PNG = os.path.join(ICON_DIR, "gdrive-sync-monitor.png")
HISTORY_MAX = 8

SNI_XML = """
<node>
  <interface name="org.kde.StatusNotifierItem">
    <method name="ContextMenu">
      <arg type="i" name="x" direction="in"/>
      <arg type="i" name="y" direction="in"/>
    </method>
    <method name="Activate">
      <arg type="i" name="x" direction="in"/>
      <arg type="i" name="y" direction="in"/>
    </method>
    <method name="SecondaryActivate">
      <arg type="i" name="x" direction="in"/>
      <arg type="i" name="y" direction="in"/>
    </method>
    <method name="Scroll">
      <arg type="i" name="delta" direction="in"/>
      <arg type="s" name="orientation" direction="in"/>
    </method>
    <signal name="NewTitle"/>
    <signal name="NewIcon"/>
    <signal name="NewAttentionIcon"/>
    <signal name="NewOverlayIcon"/>
    <signal name="NewToolTip"/>
    <signal name="NewStatus">
      <arg type="s" name="status"/>
    </signal>
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="WindowId" type="i" access="read"/>
    <property name="IconThemePath" type="s" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconPixmap" type="a(iiay)" access="read"/>
    <property name="OverlayIconName" type="s" access="read"/>
    <property name="OverlayIconPixmap" type="a(iiay)" access="read"/>
    <property name="AttentionIconName" type="s" access="read"/>
    <property name="AttentionIconPixmap" type="a(iiay)" access="read"/>
    <property name="AttentionMovieName" type="s" access="read"/>
    <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
  </interface>
</node>
"""

CSS = b"""
window.mini-popup {
    background-color: rgba(24, 24, 37, 0.97);
    color: #cdd6f4;
    border-radius: 12px;
    border: 1px solid rgba(137, 180, 250, 0.35);
}
.header-box {
    background-color: rgba(30, 30, 46, 0.95);
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    border-top-left-radius: 12px;
    border-top-right-radius: 12px;
    padding: 10px 12px;
}
.footer-box {
    background-color: rgba(30, 30, 46, 0.95);
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    border-bottom-left-radius: 12px;
    border-bottom-right-radius: 12px;
    padding: 6px 12px;
}
.title-lbl {
    font-weight: bold;
    font-size: 13px;
    color: #ffffff;
}
.status-ok {
    color: #a6e3a1;
    font-size: 11px;
    font-weight: bold;
}
.status-err {
    color: #f38ba8;
    font-size: 11px;
    font-weight: bold;
}
.section-lbl {
    font-weight: bold;
    font-size: 11px;
    color: #89b4fa;
    margin-top: 6px;
}
.dim-lbl {
    color: #a6adc8;
    font-size: 11px;
}
.card-box {
    background-color: rgba(49, 50, 68, 0.65);
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.06);
    padding: 7px 9px;
}
.file-lbl {
    font-weight: 600;
    font-size: 11.5px;
    color: #cdd6f4;
}
.mini-btn {
    background-color: rgba(69, 71, 90, 0.7);
    color: #cdd6f4;
    border: none;
    border-radius: 6px;
    padding: 3px 8px;
    font-size: 11px;
}
.mini-btn:hover {
    background-color: rgba(137, 180, 250, 0.35);
    color: #ffffff;
}
progressbar trough {
    min-height: 6px;
    border-radius: 3px;
    background-color: rgba(17, 17, 27, 0.8);
}
progressbar progress {
    min-height: 6px;
    border-radius: 3px;
    background-color: #89b4fa;
}
"""


def rc_call(path):
    req = urllib.request.Request(
        f"{RC}/{path}", data=b"{}", headers={"Content-Type": "application/json"}
    )
    with urllib.request.urlopen(req, timeout=2.5) as r:
        return json.loads(r.read().decode())


def human(n):
    n = float(n or 0)
    for unit in ("B", "KiB", "MiB", "GiB", "TiB"):
        if n < 1024 or unit == "TiB":
            return f"{n:.0f} {unit}" if unit == "B" else f"{n:.1f} {unit}"
        n /= 1024


def human_eta(s):
    if s is None:
        return "-"
    s = int(s)
    if s < 60:
        return f"{s}s"
    if s < 3600:
        return f"{s // 60}m {s % 60}s"
    return f"{s // 3600}h {(s % 3600) // 60}m"


def load_tray_pixmaps():
    if Image is None:
        return []
    path = next((p for p in (ICON_BASE_PNG, ICON_PNG) if os.path.exists(p)), None)
    if path is None:
        return []
    im = Image.open(path).convert("RGBA")
    out = []
    for sz in (24, 32, 48, 64):
        scaled = im.resize((sz, sz), Image.Resampling.LANCZOS)
        r, g, b, a = scaled.split()
        argb = Image.merge("RGBA", (a, r, g, b)).tobytes()
        out.append((sz, sz, argb))
    return out


def open_gdrive_folder():
    Gio.AppInfo.launch_default_for_uri(f"file://{GDRIVE_DIR}", None)


class MiniStatusWindow(Gtk.Window):
    POPUP_W = 380
    POPUP_H = 440

    def __init__(self, app):
        super().__init__(application=app, title="Google Drive Sync Monitor")
        self.get_style_context().add_class("mini-popup")
        self.set_decorated(False)
        self.set_resizable(False)
        self.set_size_request(self.POPUP_W, self.POPUP_H)

        self.use_layer_shell = (
            GtkLayerShell is not None and GtkLayerShell.is_supported()
        )
        if self.use_layer_shell:
            GtkLayerShell.init_for_window(self)
            GtkLayerShell.set_layer(self, GtkLayerShell.Layer.TOP)
            GtkLayerShell.set_anchor(self, GtkLayerShell.Edge.BOTTOM, True)
            GtkLayerShell.set_anchor(self, GtkLayerShell.Edge.RIGHT, True)
            GtkLayerShell.set_margin(self, GtkLayerShell.Edge.BOTTOM, 10)
            GtkLayerShell.set_margin(self, GtkLayerShell.Edge.RIGHT, 10)
            GtkLayerShell.set_keyboard_mode(self, GtkLayerShell.KeyboardMode.ON_DEMAND)
        else:
            self.set_type_hint(Gdk.WindowTypeHint.UTILITY)
            self.set_keep_above(True)
            self.set_skip_taskbar_hint(True)
            self.set_skip_pager_hint(True)
            self._position_bottom_right()

        self.connect("delete-event", self._on_delete)
        self.connect("key-press-event", self._on_key_press)

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.add(root)

        # Header
        hdr = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        hdr.get_style_context().add_class("header-box")
        root.pack_start(hdr, False, False, 0)

        icon_path = next(
            (p for p in (ICON_PNG, ICON_BASE_PNG) if os.path.exists(p)), None
        )
        if icon_path:
            pix = GdkPixbuf.Pixbuf.new_from_file_at_scale(icon_path, 24, 24, True)
            hdr.pack_start(Gtk.Image.new_from_pixbuf(pix), False, False, 0)

        title_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1)
        title_lbl = Gtk.Label(label="Google Drive", xalign=0)
        title_lbl.get_style_context().add_class("title-lbl")
        title_col.pack_start(title_lbl, False, False, 0)

        self.status_lbl = Gtk.Label(label="● Connecting...", xalign=0)
        self.status_lbl.get_style_context().add_class("dim-lbl")
        title_col.pack_start(self.status_lbl, False, False, 0)
        hdr.pack_start(title_col, True, True, 0)

        open_btn = Gtk.Button(label="Open")
        open_btn.get_style_context().add_class("mini-btn")
        open_btn.set_tooltip_text("Open Google Drive folder")
        open_btn.connect("clicked", lambda *_: open_gdrive_folder())
        hdr.pack_start(open_btn, False, False, 0)

        close_btn = Gtk.Button(label="✕")
        close_btn.get_style_context().add_class("mini-btn")
        close_btn.set_tooltip_text("Hide to System Tray")
        close_btn.connect("clicked", lambda *_: self.hide())
        hdr.pack_start(close_btn, False, False, 0)

        # Stats summary bar
        self.stats_lbl = Gtk.Label(label="Loading stats...", xalign=0)
        self.stats_lbl.set_line_wrap(True)
        self.stats_lbl.get_style_context().add_class("dim-lbl")
        self.stats_lbl.set_margin_start(12)
        self.stats_lbl.set_margin_end(12)
        self.stats_lbl.set_margin_top(8)
        self.stats_lbl.set_margin_bottom(4)
        root.pack_start(self.stats_lbl, False, False, 0)

        # Scrollable body
        scroll = Gtk.ScrolledWindow()
        scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        root.pack_start(scroll, True, True, 0)

        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        body.set_margin_start(12)
        body.set_margin_end(12)
        body.set_margin_top(4)
        body.set_margin_bottom(8)
        scroll.add(body)

        body.pack_start(self._section("Active Transfers"), False, False, 0)
        self.active_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        body.pack_start(self.active_box, False, False, 0)

        body.pack_start(self._section("Upload Queue"), False, False, 0)
        self.queue_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        body.pack_start(self.queue_box, False, False, 0)

        body.pack_start(self._section("Recently Completed"), False, False, 0)
        self.hist_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=5)
        body.pack_start(self.hist_box, False, False, 0)

        # Footer
        ftr = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
        ftr.get_style_context().add_class("footer-box")
        root.pack_start(ftr, False, False, 0)

        self.footer_lbl = Gtk.Label(label="Live rclone monitor", xalign=0)
        self.footer_lbl.get_style_context().add_class("dim-lbl")
        ftr.pack_start(self.footer_lbl, True, True, 0)

        quit_btn = Gtk.Button(label="Quit Tray")
        quit_btn.get_style_context().add_class("mini-btn")
        quit_btn.connect("clicked", lambda *_: app.quit())
        ftr.pack_start(quit_btn, False, False, 0)

    def _position_bottom_right(self):
        display = Gdk.Display.get_default()
        if display is None:
            return
        mon = display.get_primary_monitor() or display.get_monitor(0)
        if mon is None:
            return
        area = mon.get_workarea()
        x = max(area.x, area.x + area.width - self.POPUP_W - 12)
        y = max(area.y, area.y + area.height - self.POPUP_H - 12)
        self.move(x, y)

    def _on_delete(self, *_):
        self.hide()
        return True

    def _on_key_press(self, _, event):
        if event.keyval == Gdk.KEY_Escape:
            self.hide()
            return True
        return False

    @staticmethod
    def _section(text):
        lbl = Gtk.Label(label=text, xalign=0)
        lbl.get_style_context().add_class("section-lbl")
        return lbl

    @staticmethod
    def _clear(box):
        for ch in box.get_children():
            box.remove(ch)

    @staticmethod
    def _card(name, detail, fraction=None, pct_text=None):
        card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
        card.get_style_context().add_class("card-box")

        nl = Gtk.Label(label=name, xalign=0)
        nl.set_ellipsize(Pango.EllipsizeMode.MIDDLE)
        nl.get_style_context().add_class("file-lbl")
        card.pack_start(nl, False, False, 0)

        if fraction is not None:
            bar = Gtk.ProgressBar()
            if fraction < 0:
                bar.pulse()
            else:
                bar.set_fraction(min(max(fraction, 0.0), 1.0))
            if pct_text:
                bar.set_show_text(True)
                bar.set_text(pct_text)
            card.pack_start(bar, False, False, 0)

        dl = Gtk.Label(label=detail, xalign=0)
        dl.set_ellipsize(Pango.EllipsizeMode.END)
        dl.get_style_context().add_class("dim-lbl")
        card.pack_start(dl, False, False, 0)
        return card

    def update_view(self, data, history):
        ctx = self.status_lbl.get_style_context()
        ctx.remove_class("status-ok")
        ctx.remove_class("status-err")
        ctx.remove_class("dim-lbl")

        if data is None:
            ctx.add_class("dim-lbl")
            self.status_lbl.set_text("● Connecting...")
            return

        if not data["ok"]:
            ctx.add_class("status-err")
            self.status_lbl.set_text("● Rclone Disconnected")
            self.stats_lbl.set_text(
                "Service not responding. Run: systemctl --user start rclone-gdrive.service"
            )
            self._clear(self.active_box)
            self._clear(self.queue_box)
            self._clear(self.hist_box)
            if self.get_visible():
                self.show_all()
            return

        stats, vfs, queue = data["stats"], data["vfs"], data["queue"]
        transferring = stats.get("transferring", [])
        disk = vfs.get("diskCache", {})
        indexed_files = vfs.get("metadataCache", {}).get("files", 0)

        ctx.add_class("status-ok")
        if transferring or queue:
            self.status_lbl.set_text(
                f"● Syncing ({len(transferring)} active, {len(queue)} queued)"
            )
        else:
            self.status_lbl.set_text("● Active & Synced")

        self.stats_lbl.set_text(
            f"Speed: {human(stats.get('speed', 0))}/s  |  "
            f"SSD Cache: {human(disk.get('bytesUsed', 0))} ({disk.get('files', 0)} files)  |  "
            f"Indexed: {indexed_files} files"
        )

        self._clear(self.active_box)
        if not transferring:
            idle = Gtk.Label(label="No active transfers.", xalign=0)
            idle.get_style_context().add_class("dim-lbl")
            self.active_box.pack_start(idle, False, False, 0)
        for t in transferring:
            size = t.get("size", 0) or 0
            done = t.get("bytes", 0) or 0
            frac = (done / size) if size and done else -1
            pct = f"{frac * 100:.0f}%" if frac >= 0 else "Starting..."
            detail = (
                f"{human(done)} / {human(size)}  |  {human(t.get('speed', 0))}/s  |  "
                f"ETA {human_eta(t.get('eta'))}"
            )
            self.active_box.pack_start(
                self._card(t.get("name", "?"), detail, frac, pct), False, False, 0
            )

        self._clear(self.queue_box)
        if not queue:
            empty_q = Gtk.Label(label="Upload queue is empty.", xalign=0)
            empty_q.get_style_context().add_class("dim-lbl")
            self.queue_box.pack_start(empty_q, False, False, 0)
        for q in queue:
            state = "Uploading" if q.get("uploading") else "Waiting to upload"
            self.queue_box.pack_start(
                self._card(q.get("name", "?"), f"{state}  |  {human(q.get('size', 0))}"),
                False,
                False,
                0,
            )

        self._clear(self.hist_box)
        if not history:
            empty_h = Gtk.Label(label="No completed files in this session.", xalign=0)
            empty_h.get_style_context().add_class("dim-lbl")
            self.hist_box.pack_start(empty_h, False, False, 0)
        for name, (ts, size) in reversed(list(history.items())):
            self.hist_box.pack_start(
                self._card(name, f"Done {ts}  |  {human(size)}"), False, False, 0
            )

        if self.get_visible():
            self.show_all()


class StatusNotifierTray:
    def __init__(self, app):
        self.app = app
        self.bus = None
        self.reg_id = None
        self.name_owner_id = None
        self.watcher_watch_id = None
        self.service_name = f"org.kde.StatusNotifierItem-{os.getpid()}-1"
        self.pixmaps = load_tray_pixmaps()
        self.overlay_name = ""
        self.tooltip_sub = "Connecting to rclone..."
        self.status_str = "Active"
        self.menu_path = "/MenuBar" if Dbusmenu is not None else "/NO_DBUSMENU"

        if Dbusmenu is not None:
            self.menu_server = Dbusmenu.Server.new("/MenuBar")
            root = Dbusmenu.Menuitem.new()

            toggle_item = Dbusmenu.Menuitem.new()
            toggle_item.property_set(
                Dbusmenu.MENUITEM_PROP_LABEL, "Show / Hide Mini Status"
            )
            toggle_item.connect(
                Dbusmenu.MENUITEM_SIGNAL_ITEM_ACTIVATED,
                lambda *_: GLib.idle_add(self.app.toggle_popup),
            )
            root.child_append(toggle_item)

            open_item = Dbusmenu.Menuitem.new()
            open_item.property_set(
                Dbusmenu.MENUITEM_PROP_LABEL, "Open Google Drive Folder"
            )
            open_item.connect(
                Dbusmenu.MENUITEM_SIGNAL_ITEM_ACTIVATED,
                lambda *_: GLib.idle_add(open_gdrive_folder),
            )
            root.child_append(open_item)

            sep = Dbusmenu.Menuitem.new()
            sep.property_set(
                Dbusmenu.MENUITEM_PROP_TYPE, Dbusmenu.CLIENT_TYPES_SEPARATOR
            )
            root.child_append(sep)

            quit_item = Dbusmenu.Menuitem.new()
            quit_item.property_set(Dbusmenu.MENUITEM_PROP_LABEL, "Quit")
            quit_item.connect(
                Dbusmenu.MENUITEM_SIGNAL_ITEM_ACTIVATED,
                lambda *_: GLib.idle_add(self.app.quit),
            )
            root.child_append(quit_item)

            self.menu_server.set_root(root)
        else:
            self.menu_server = None

        self.node_info = Gio.DBusNodeInfo.new_for_xml(SNI_XML)
        self.name_owner_id = Gio.bus_own_name(
            Gio.BusType.SESSION,
            self.service_name,
            Gio.BusNameOwnerFlags.NONE,
            self._on_bus_acquired,
            self._on_name_acquired,
            None,
        )

    def _on_bus_acquired(self, conn, _name):
        self.bus = conn
        iface = self.node_info.lookup_interface("org.kde.StatusNotifierItem")
        self.reg_id = conn.register_object(
            "/StatusNotifierItem",
            iface,
            self._on_method_call,
            self._on_get_property,
            None,
        )
        self.watcher_watch_id = Gio.bus_watch_name_on_connection(
            conn,
            "org.kde.StatusNotifierWatcher",
            Gio.BusNameWatcherFlags.NONE,
            lambda *_: self._register_with_watcher(),
            None,
        )

    def _on_name_acquired(self, _conn, _name):
        self._register_with_watcher()

    def _register_with_watcher(self):
        if not self.bus:
            return
        try:
            self.bus.call(
                "org.kde.StatusNotifierWatcher",
                "/StatusNotifierWatcher",
                "org.kde.StatusNotifierWatcher",
                "RegisterStatusNotifierItem",
                GLib.Variant("(s)", (self.service_name,)),
                None,
                Gio.DBusCallFlags.NONE,
                -1,
                None,
                None,
            )
        except Exception:
            pass

    def _on_method_call(self, _conn, _sender, _path, _iface, method, _params, invocation):
        if method in ("Activate", "SecondaryActivate") or (
            method == "ContextMenu" and self.menu_server is None
        ):
            GLib.idle_add(self.app.toggle_popup)
        invocation.return_value(None)

    def _on_get_property(self, _conn, _sender, _path, _iface, prop):
        if prop == "Category":
            return GLib.Variant("s", "ApplicationStatus")
        if prop == "Id":
            return GLib.Variant("s", "gdrive-sync-monitor")
        if prop == "Title":
            return GLib.Variant("s", "Google Drive Sync Monitor")
        if prop == "Status":
            return GLib.Variant("s", self.status_str)
        if prop == "WindowId":
            return GLib.Variant("i", 0)
        if prop == "IconThemePath":
            return GLib.Variant("s", ICON_DIR)
        if prop == "Menu":
            return GLib.Variant("o", self.menu_path)
        if prop == "ItemIsMenu":
            return GLib.Variant("b", False)
        if prop == "IconName":
            return GLib.Variant("s", ICON_NAME)
        if prop == "IconPixmap":
            return GLib.Variant("a(iiay)", self.pixmaps)
        if prop == "OverlayIconName":
            return GLib.Variant("s", self.overlay_name)
        if prop == "OverlayIconPixmap":
            return GLib.Variant("a(iiay)", [])
        if prop == "AttentionIconName":
            return GLib.Variant("s", "")
        if prop == "AttentionIconPixmap":
            return GLib.Variant("a(iiay)", [])
        if prop == "AttentionMovieName":
            return GLib.Variant("s", "")
        if prop == "ToolTip":
            return GLib.Variant(
                "(sa(iiay)ss)",
                (ICON_NAME, [], "Google Drive Sync Monitor", self.tooltip_sub),
            )
        return None

    def update_state(self, is_ok, is_syncing, tooltip_sub):
        new_overlay = "emblem-synchronizing" if is_syncing else ""
        changed_overlay = new_overlay != self.overlay_name
        changed_tip = tooltip_sub != self.tooltip_sub
        self.overlay_name = new_overlay
        self.tooltip_sub = tooltip_sub
        if not self.bus:
            return
        try:
            if changed_overlay:
                self.bus.emit_signal(
                    None,
                    "/StatusNotifierItem",
                    "org.kde.StatusNotifierItem",
                    "NewOverlayIcon",
                    None,
                )
            if changed_tip:
                self.bus.emit_signal(
                    None,
                    "/StatusNotifierItem",
                    "org.kde.StatusNotifierItem",
                    "NewToolTip",
                    None,
                )
        except Exception:
            pass


class SyncMonitorApp(Gtk.Application):
    def __init__(self):
        super().__init__(
            application_id="local.gdrive.SyncMonitor",
            flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE,
        )
        self.win = None
        self.tray = None
        self.lock = threading.Lock()
        self.data = None
        self.prev_active = {}
        self.history = OrderedDict()

    def do_startup(self):
        Gtk.Application.do_startup(self)
        self.hold()

        provider = Gtk.CssProvider()
        provider.load_from_data(CSS)
        screen = Gdk.Screen.get_default()
        if screen is not None:
            Gtk.StyleContext.add_provider_for_screen(
                screen, provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
            )

        self.win = MiniStatusWindow(self)
        self.tray = StatusNotifierTray(self)
        threading.Thread(target=self._poll, daemon=True).start()
        GLib.timeout_add(1000, self._tick)

    def do_command_line(self, command_line):
        args = command_line.get_arguments()
        background = "--background" in args
        if not background:
            if command_line.get_is_remote():
                self.toggle_popup()
            else:
                self.show_popup()
        return 0

    def show_popup(self):
        if self.win:
            self._tick()
            if not self.win.use_layer_shell:
                self.win._position_bottom_right()
            self.win.show_all()
            self.win.present()

    def toggle_popup(self):
        if not self.win:
            return
        if self.win.get_visible():
            self.win.hide()
        else:
            self.show_popup()

    def _poll(self):
        while True:
            try:
                stats = rc_call("core/stats")
                vfs = rc_call("vfs/stats")
                queue = rc_call("vfs/queue").get("queue", [])
                res = {"ok": True, "stats": stats, "vfs": vfs, "queue": queue}
            except Exception as e:  # noqa: BLE001
                res = {"ok": False, "err": str(e)}
            with self.lock:
                self.data = res
            time.sleep(1)

    def _tick(self):
        with self.lock:
            data = self.data
        if data and data["ok"]:
            stats = data["stats"]
            queue = data["queue"]
            active = {t["name"]: t for t in stats.get("transferring", [])}
            for name, t in self.prev_active.items():
                if name not in active:
                    self.history[name] = (time.strftime("%H:%M:%S"), t.get("size", 0))
                    self.history.move_to_end(name)
                    while len(self.history) > HISTORY_MAX:
                        self.history.popitem(last=False)
            self.prev_active = active

            is_syncing = bool(active or queue)
            tip = (
                f"Syncing {len(active)} file(s) ({human(stats.get('speed', 0))}/s)"
                if is_syncing
                else "Google Drive active & synced (click for status)"
            )
            self.tray.update_state(True, is_syncing, tip)
        elif data is not None:
            self.tray.update_state(False, False, "Rclone disconnected")

        if self.win:
            self.win.update_view(data, self.history)
        return True


if __name__ == "__main__":
    SyncMonitorApp().run(sys.argv)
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
