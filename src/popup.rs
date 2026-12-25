use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;

use rustix::event::{PollFd, PollFlags, poll};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
    wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use x11rb::connection::Connection as X11Connection;
use x11rb::protocol::Event as XEvent;
use x11rb::protocol::xproto::{
    AtomEnum, BackingStore, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, ImageFormat, PropMode, WindowClass,
};

use crate::rclone::SharedState;
use crate::render::{HEIGHT, HitTargets, Renderer, WIDTH};

#[derive(Clone, Copy)]
pub enum PopupCommand {
    Show,
    Hide,
    Toggle,
    Redraw,
    Quit,
}

#[derive(Clone)]
pub struct PopupHandle {
    tx: mpsc::Sender<PopupCommand>,
    wake: std::sync::Arc<std::sync::Mutex<UnixStream>>,
}

impl PopupHandle {
    pub fn send(&self, cmd: PopupCommand) {
        let _ = self.tx.send(cmd);
        if let Ok(mut w) = self.wake.lock() {
            let _ = w.write_all(&[1]);
        }
    }
}

pub fn create_popup_channel() -> (PopupHandle, mpsc::Receiver<PopupCommand>, UnixStream) {
    let (tx, rx) = mpsc::channel();
    let (wake_rx, wake_tx) = UnixStream::pair().expect("unix socket pair");
    let _ = wake_rx.set_nonblocking(true);
    let _ = wake_tx.set_nonblocking(true);
    let handle = PopupHandle {
        tx,
        wake: std::sync::Arc::new(std::sync::Mutex::new(wake_tx)),
    };
    (handle, rx, wake_rx)
}

fn open_gdrive(gdrive_dir: &str) {
    let _ = Command::new("xdg-open").arg(gdrive_dir).spawn();
}

pub fn run_event_loop(
    shared: SharedState,
    gdrive_dir: String,
    start_visible: bool,
    rx: mpsc::Receiver<PopupCommand>,
    wake_rx: UnixStream,
) {
    if env::var_os("WAYLAND_DISPLAY").is_some() {
        match run_wayland(
            shared.clone(),
            gdrive_dir.clone(),
            start_visible,
            &rx,
            &wake_rx,
        ) {
            Ok(()) => return,
            Err(e) => eprintln!("Wayland popup backend unavailable ({}), trying X11...", e),
        }
    }
    if env::var_os("DISPLAY").is_some() {
        if let Err(e) = run_x11(shared, gdrive_dir, start_visible, &rx, &wake_rx) {
            eprintln!("X11 popup backend unavailable ({}), running tray-only.", e);
        } else {
            return;
        }
    }
    // Headless/tray-only command loop fallback
    while let Ok(cmd) = rx.recv() {
        if matches!(cmd, PopupCommand::Quit) {
            return;
        }
    }
}

fn drain_wake(wake_rx: &UnixStream) {
    let mut s = wake_rx;
    let mut buf = [0u8; 64];
    loop {
        match s.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

// ================================
// Wayland Backend (wlr-layer-shell + xdg-shell fallback)
// ================================

struct WlState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    xdg_wm_base: Option<xdg_wm_base::XdgWmBase>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,

    surface: Option<wl_surface::WlSurface>,
    layer_surface: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    xdg_toplevel: Option<xdg_toplevel::XdgToplevel>,

    shm_file: File,
    shm_pool: Option<wl_shm_pool::WlShmPool>,
    buffers: [Option<wl_buffer::WlBuffer>; 2],
    buf_idx: usize,
    configured: bool,
    visible: bool,
    should_quit: bool,

    pointer_pos: Option<(f64, f64)>,
    scroll_y: i32,
    pulse_tick: u32,
    hits: HitTargets,
    bgra: Vec<u8>,
    renderer: Renderer,
    shared: SharedState,
    gdrive_dir: String,
    qh: QueueHandle<Self>,
}

fn create_shm_file(byte_size: usize) -> Result<(File, PathBuf), String> {
    let dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let path = PathBuf::from(dir).join(format!("gdrive-sync-monitor-shm-{}", std::process::id()));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.set_len(byte_size as u64).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&path);
    Ok((file, path))
}

impl WlState {
    fn show(&mut self) {
        if self.visible {
            return;
        }
        let Some(comp) = self.compositor.clone() else { return; };
        let Some(shm) = self.shm.clone() else { return; };

        let surf = comp.create_surface(&self.qh, ());
        self.configured = false;

        if let Some(ls) = self.layer_shell.clone() {
            let lsurf = ls.get_layer_surface(
                &surf,
                None,
                zwlr_layer_shell_v1::Layer::Top,
                "gdrive-sync-monitor".into(),
                &self.qh,
                (),
            );
            lsurf.set_size(WIDTH, HEIGHT);
            lsurf.set_anchor(
                zwlr_layer_surface_v1::Anchor::Bottom | zwlr_layer_surface_v1::Anchor::Right,
            );
            lsurf.set_margin(0, 10, 10, 0);
            lsurf.set_keyboard_interactivity(
                zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
            );
            surf.commit();
            self.layer_surface = Some(lsurf);
        } else if let Some(wm) = self.xdg_wm_base.clone() {
            let xsurf = wm.get_xdg_surface(&surf, &self.qh, ());
            let xtop = xsurf.get_toplevel(&self.qh, ());
            xtop.set_title("Google Drive Sync Monitor".into());
            xtop.set_app_id("local.gdrive.SyncMonitor".into());
            xtop.set_min_size(WIDTH as i32, HEIGHT as i32);
            xtop.set_max_size(WIDTH as i32, HEIGHT as i32);
            surf.commit();
            self.xdg_surface = Some(xsurf);
            self.xdg_toplevel = Some(xtop);
        } else {
            surf.destroy();
            return;
        }

        if self.shm_pool.is_none() {
            let stride = (WIDTH * 4) as i32;
            let frame_bytes = (stride * HEIGHT as i32) as usize;
            let pool = shm.create_pool(self.shm_file.as_fd(), (frame_bytes * 2) as i32, &self.qh, ());
            let b0 = pool.create_buffer(
                0,
                WIDTH as i32,
                HEIGHT as i32,
                stride,
                wl_shm::Format::Argb8888,
                &self.qh,
                (),
            );
            let b1 = pool.create_buffer(
                frame_bytes as i32,
                WIDTH as i32,
                HEIGHT as i32,
                stride,
                wl_shm::Format::Argb8888,
                &self.qh,
                (),
            );
            self.shm_pool = Some(pool);
            self.buffers = [Some(b0), Some(b1)];
        }

        self.surface = Some(surf);
        self.visible = true;
    }

    fn hide(&mut self) {
        if !self.visible {
            return;
        }
        if let Some(ls) = self.layer_surface.take() {
            ls.destroy();
        }
        if let Some(xt) = self.xdg_toplevel.take() {
            xt.destroy();
        }
        if let Some(xs) = self.xdg_surface.take() {
            xs.destroy();
        }
        if let Some(s) = self.surface.take() {
            s.destroy();
        }
        self.configured = false;
        self.visible = false;
        self.pointer_pos = None;
    }

    fn redraw(&mut self) {
        if !self.visible || !self.configured {
            return;
        }
        let state = self.shared.lock().unwrap().state.clone();
        self.pulse_tick = self.pulse_tick.wrapping_add(1);
        let hits = self.renderer.render(
            &state,
            self.scroll_y,
            self.pulse_tick,
            self.pointer_pos,
            &mut self.bgra,
        );
        self.hits = hits;
        self.scroll_y = self.scroll_y.clamp(0, hits.max_scroll);

        let frame_bytes = (WIDTH * HEIGHT * 4) as usize;
        let offset = (self.buf_idx * frame_bytes) as u64;
        if self.shm_file.seek(SeekFrom::Start(offset)).is_ok()
            && self.shm_file.write_all(&self.bgra).is_ok()
        {
            let _ = self.shm_file.flush();
            if let (Some(surf), Some(buf)) = (&self.surface, &self.buffers[self.buf_idx]) {
                surf.attach(Some(buf), 0, 0);
                surf.damage_buffer(0, 0, WIDTH as i32, HEIGHT as i32);
                surf.commit();
                self.buf_idx = 1 - self.buf_idx;
            }
        }
    }

    fn handle_click(&mut self, x: f64, y: f64) {
        if self.hits.open_btn.contains(x, y) {
            open_gdrive(&self.gdrive_dir);
        } else if self.hits.close_btn.contains(x, y) {
            self.hide();
        } else if self.hits.quit_btn.contains(x, y) {
            self.should_quit = true;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for WlState {
    fn event(
        state: &mut Self,
        reg: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(reg.bind(name, version.min(4), qh, ()));
                }
                "wl_shm" => {
                    state.shm = Some(reg.bind(name, version.min(1), qh, ()));
                }
                "wl_seat" => {
                    state.seat = Some(reg.bind(name, version.min(5), qh, ()));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(reg.bind(name, version.min(4), qh, ()));
                }
                "xdg_wm_base" => {
                    state.xdg_wm_base = Some(reg.bind(name, version.min(2), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WlState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities: wayland_client::WEnum::Value(caps) } = event {
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WlState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter { surface_x, surface_y, .. }
            | wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                state.pointer_pos = Some((surface_x, surface_y));
                state.redraw();
            }
            wl_pointer::Event::Leave { .. } => {
                state.pointer_pos = None;
                state.redraw();
            }
            wl_pointer::Event::Button {
                button: 272,
                state: wayland_client::WEnum::Value(wl_pointer::ButtonState::Released),
                ..
            } => {
                if let Some((x, y)) = state.pointer_pos {
                    state.handle_click(x, y);
                }
            }
            wl_pointer::Event::Axis {
                axis: wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                let delta = if value > 0.0 { 24 } else { -24 };
                let next = (state.scroll_y + delta).clamp(0, state.hits.max_scroll);
                if next != state.scroll_y {
                    state.scroll_y = next;
                    state.redraw();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WlState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key: 1, // Linux evdev KEY_ESC
            state: wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            state.hide();
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for WlState {
    fn event(
        state: &mut Self,
        ls: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                ls.ack_configure(serial);
                state.configured = true;
                state.redraw();
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.hide();
            }
            _ => {}
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WlState {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for WlState {
    fn event(
        state: &mut Self,
        xs: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xs.ack_configure(serial);
            state.configured = true;
            state.redraw();
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for WlState {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Close = event {
            state.hide();
        }
    }
}

delegate_noop!(WlState: ignore wl_compositor::WlCompositor);
delegate_noop!(WlState: ignore wl_surface::WlSurface);
delegate_noop!(WlState: ignore wl_shm::WlShm);
delegate_noop!(WlState: ignore wl_shm_pool::WlShmPool);
delegate_noop!(WlState: ignore wl_buffer::WlBuffer);
delegate_noop!(WlState: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);

fn run_wayland(
    shared: SharedState,
    gdrive_dir: String,
    start_visible: bool,
    rx: &mpsc::Receiver<PopupCommand>,
    wake_rx: &UnixStream,
) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let display = conn.display();
    let mut eq = conn.new_event_queue::<WlState>();
    let qh = eq.handle();

    let frame_bytes = (WIDTH * HEIGHT * 4) as usize;
    let (shm_file, _) = create_shm_file(frame_bytes * 2)?;

    let mut state = WlState {
        compositor: None,
        shm: None,
        seat: None,
        layer_shell: None,
        xdg_wm_base: None,
        pointer: None,
        keyboard: None,
        surface: None,
        layer_surface: None,
        xdg_surface: None,
        xdg_toplevel: None,
        shm_file,
        shm_pool: None,
        buffers: [None, None],
        buf_idx: 0,
        configured: false,
        visible: false,
        should_quit: false,
        pointer_pos: None,
        scroll_y: 0,
        pulse_tick: 0,
        hits: HitTargets::default(),
        bgra: Vec::with_capacity(frame_bytes),
        renderer: Renderer::new(),
        shared,
        gdrive_dir,
        qh: qh.clone(),
    };

    display.get_registry(&qh, ());
    eq.roundtrip(&mut state).map_err(|e| e.to_string())?;
    eq.roundtrip(&mut state).map_err(|e| e.to_string())?;

    if state.compositor.is_none() || state.shm.is_none() {
        return Err("Missing wl_compositor or wl_shm".into());
    }

    if start_visible {
        state.show();
    }

    while !state.should_quit {
        let _ = eq.dispatch_pending(&mut state);
        let _ = conn.flush();

        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                PopupCommand::Show => state.show(),
                PopupCommand::Hide => state.hide(),
                PopupCommand::Toggle => {
                    if state.visible {
                        state.hide();
                    } else {
                        state.show();
                    }
                }
                PopupCommand::Redraw => state.redraw(),
                PopupCommand::Quit => {
                    state.should_quit = true;
                    break;
                }
            }
        }
        if state.should_quit {
            break;
        }
        let _ = eq.dispatch_pending(&mut state);
        let _ = conn.flush();

        if let Some(guard) = conn.prepare_read() {
            let (wl_ready, wake_ready) = {
                let wl_fd = guard.connection_fd();
                let wake_fd = wake_rx.as_fd();
                let mut fds = [
                    PollFd::new(&wl_fd, PollFlags::IN),
                    PollFd::new(&wake_fd, PollFlags::IN),
                ];
                let _ = poll(&mut fds, -1);
                (
                    fds[0].revents().contains(PollFlags::IN),
                    fds[1].revents().contains(PollFlags::IN),
                )
            };
            if wl_ready {
                let _ = guard.read();
            } else {
                drop(guard);
            }
            if wake_ready {
                drain_wake(wake_rx);
            }
        } else {
            let _ = eq.dispatch_pending(&mut state);
        }
    }

    state.hide();
    let _ = conn.flush();
    Ok(())
}

// ================================
// X11 Fallback Backend (x11rb)
// ================================

fn x11_bottom_right_pos(conn: &impl X11Connection, screen_num: usize) -> (i16, i16) {
    let screen = &conn.setup().roots[screen_num];
    let sw = screen.width_in_pixels as i32;
    let sh = screen.height_in_pixels as i32;
    if let (Ok(wa_atom), Ok(cur_atom)) = (
        conn.intern_atom(false, b"_NET_WORKAREA"),
        conn.intern_atom(false, b"_NET_CURRENT_DESKTOP"),
    ) && let (Ok(wa_r), Ok(cur_r)) = (wa_atom.reply(), cur_atom.reply())
    {
        let desktop = conn
            .get_property(false, screen.root, cur_r.atom, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().and_then(|mut it| it.next()))
            .unwrap_or(0) as usize;
        if let Some(Some(vals)) = conn
            .get_property(false, screen.root, wa_r.atom, AtomEnum::CARDINAL, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.value32().map(|it| it.collect::<Vec<u32>>()))
            && vals.len() >= (desktop + 1) * 4
        {
            let i = desktop * 4;
            let wx = vals[i] as i32;
            let wy = vals[i + 1] as i32;
            let ww = vals[i + 2] as i32;
            let wh = vals[i + 3] as i32;
            return (
                (wx + ww - WIDTH as i32 - 12).max(wx) as i16,
                (wy + wh - HEIGHT as i32 - 12).max(wy) as i16,
            );
        }
    }
    ((sw - WIDTH as i32 - 12).max(0) as i16, (sh - HEIGHT as i32 - 48).max(0) as i16)
}

fn run_x11(
    shared: SharedState,
    gdrive_dir: String,
    start_visible: bool,
    rx: &mpsc::Receiver<PopupCommand>,
    wake_rx: &UnixStream,
) -> Result<(), String> {
    let (conn, screen_num) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let screen = &conn.setup().roots[screen_num];
    let win = conn.generate_id().map_err(|e| e.to_string())?;
    let gc = conn.generate_id().map_err(|e| e.to_string())?;
    let (x, y) = x11_bottom_right_pos(&conn, screen_num);

    conn.create_window(
        x11rb::COPY_FROM_PARENT as u8,
        win,
        screen.root,
        x,
        y,
        WIDTH as u16,
        HEIGHT as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(0x00181825)
            .override_redirect(0)
            .backing_store(BackingStore::WHEN_MAPPED)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION
                    | EventMask::LEAVE_WINDOW
                    | EventMask::KEY_PRESS,
            ),
    )
    .map_err(|e| e.to_string())?;

    // Set window type UTILITY & skip taskbar/pager + keep above
    if let (Ok(wt), Ok(wt_util), Ok(wm_state), Ok(st_above), Ok(st_skip_tb), Ok(st_skip_pg), Ok(motif)) = (
        conn.intern_atom(false, b"_NET_WM_WINDOW_TYPE"),
        conn.intern_atom(false, b"_NET_WM_WINDOW_TYPE_UTILITY"),
        conn.intern_atom(false, b"_NET_WM_STATE"),
        conn.intern_atom(false, b"_NET_WM_STATE_ABOVE"),
        conn.intern_atom(false, b"_NET_WM_STATE_SKIP_TASKBAR"),
        conn.intern_atom(false, b"_NET_WM_STATE_SKIP_PAGER"),
        conn.intern_atom(false, b"_MOTIF_WM_HINTS"),
    ) && let (Ok(wt), Ok(wt_util), Ok(wm_state), Ok(st_above), Ok(st_skip_tb), Ok(st_skip_pg), Ok(motif)) = (
        wt.reply(),
        wt_util.reply(),
        wm_state.reply(),
        st_above.reply(),
        st_skip_tb.reply(),
        st_skip_pg.reply(),
        motif.reply(),
    ) {
        let _ = x11rb::wrapper::ConnectionExt::change_property32(
            &conn,
            PropMode::REPLACE,
            win,
            wt.atom,
            AtomEnum::ATOM,
            &[wt_util.atom],
        );
        let _ = x11rb::wrapper::ConnectionExt::change_property32(
            &conn,
            PropMode::REPLACE,
            win,
            wm_state.atom,
            AtomEnum::ATOM,
            &[st_above.atom, st_skip_tb.atom, st_skip_pg.atom],
        );
        // Borderless via Motif hints: flags=2 (decorations), decorations=0
        let _ = x11rb::wrapper::ConnectionExt::change_property32(
            &conn,
            PropMode::REPLACE,
            win,
            motif.atom,
            motif.atom,
            &[2, 0, 0, 0, 0],
        );
    }
    let _ = conn.change_window_attributes(win, &ChangeWindowAttributesAux::new());
    conn.create_gc(gc, win, &CreateGCAux::new())
        .map_err(|e| e.to_string())?;
    let _ = conn.flush();

    let renderer = Renderer::new();
    let mut bgra = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    let mut visible = false;
    let mut scroll_y = 0i32;
    let mut pulse_tick = 0u32;
    let mut hover_pos: Option<(f64, f64)> = None;
    let mut hits = HitTargets::default();

    let show_win = |conn: &x11rb::rust_connection::RustConnection, vis: &mut bool| {
        if !*vis {
            let (nx, ny) = x11_bottom_right_pos(conn, screen_num);
            let _ = conn.configure_window(win, &ConfigureWindowAux::new().x(nx as i32).y(ny as i32));
            let _ = conn.map_window(win);
            let _ = conn.flush();
            *vis = true;
        }
    };
    let hide_win = |conn: &x11rb::rust_connection::RustConnection, vis: &mut bool| {
        if *vis {
            let _ = conn.unmap_window(win);
            let _ = conn.flush();
            *vis = false;
        }
    };
    let draw_win = |conn: &x11rb::rust_connection::RustConnection,
                    vis: bool,
                    scroll_y: &mut i32,
                    pulse_tick: &mut u32,
                    hover_pos: Option<(f64, f64)>,
                    hits: &mut HitTargets,
                    bgra: &mut Vec<u8>| {
        if !vis {
            return;
        }
        let st = shared.lock().unwrap().state.clone();
        *pulse_tick = pulse_tick.wrapping_add(1);
        *hits = renderer.render(&st, *scroll_y, *pulse_tick, hover_pos, bgra);
        *scroll_y = (*scroll_y).clamp(0, hits.max_scroll);
        let _ = conn.put_image(
            ImageFormat::Z_PIXMAP,
            win,
            gc,
            WIDTH as u16,
            HEIGHT as u16,
            0,
            0,
            0,
            screen.root_depth,
            bgra,
        );
        let _ = conn.flush();
    };

    if start_visible {
        show_win(&conn, &mut visible);
        draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
    }

    let mut should_quit = false;
    while !should_quit {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                PopupCommand::Show => {
                    show_win(&conn, &mut visible);
                    draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                }
                PopupCommand::Hide => {
                    hide_win(&conn, &mut visible);
                }
                PopupCommand::Toggle => {
                    if visible {
                        hide_win(&conn, &mut visible);
                    } else {
                        show_win(&conn, &mut visible);
                        draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                    }
                }
                PopupCommand::Redraw => {
                    draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                }
                PopupCommand::Quit => {
                    should_quit = true;
                    break;
                }
            }
        }
        if should_quit {
            break;
        }

        while let Ok(Some(ev)) = conn.poll_for_event() {
            match ev {
                XEvent::Expose(_) => {
                    draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                }
                XEvent::MotionNotify(m) => {
                    hover_pos = Some((m.event_x as f64, m.event_y as f64));
                    draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                }
                XEvent::LeaveNotify(_) => {
                    hover_pos = None;
                    draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                }
                XEvent::ButtonRelease(b) => {
                    if b.detail == 1 {
                        let (px, py) = (b.event_x as f64, b.event_y as f64);
                        if hits.open_btn.contains(px, py) {
                            open_gdrive(&gdrive_dir);
                        } else if hits.close_btn.contains(px, py) {
                            hide_win(&conn, &mut visible);
                        } else if hits.quit_btn.contains(px, py) {
                            should_quit = true;
                        }
                    } else if b.detail == 4 || b.detail == 5 {
                        let delta = if b.detail == 5 { 24 } else { -24 };
                        let next = (scroll_y + delta).clamp(0, hits.max_scroll);
                        if next != scroll_y {
                            scroll_y = next;
                            draw_win(&conn, visible, &mut scroll_y, &mut pulse_tick, hover_pos, &mut hits, &mut bgra);
                        }
                    }
                }
                XEvent::KeyPress(k) if k.detail == 9 => {
                    hide_win(&conn, &mut visible);
                }
                _ => {}
            }
        }
        if should_quit {
            break;
        }

        let x_fd = conn.stream().as_raw_fd_borrowed();
        let wake_fd = wake_rx.as_fd();
        let mut fds = [
            PollFd::new(&x_fd, PollFlags::IN),
            PollFd::new(&wake_fd, PollFlags::IN),
        ];
        let _ = poll(&mut fds, -1);
        if fds[1].revents().contains(PollFlags::IN) {
            drain_wake(wake_rx);
        }
    }
    Ok(())
}

trait RawFdBorrow {
    fn as_raw_fd_borrowed(&self) -> std::os::fd::BorrowedFd<'_>;
}

impl RawFdBorrow for x11rb::rust_connection::DefaultStream {
    fn as_raw_fd_borrowed(&self) -> std::os::fd::BorrowedFd<'_> {
        self.as_fd()
    }
}
