use std::fs;
use std::io::Cursor;
use std::process::Command;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint,
    PremultipliedColorU8, Rect, Transform,
};

use crate::rclone::{MonitorState, human_bytes, human_eta};

pub const WIDTH: u32 = 440;
pub const HEIGHT: u32 = 490;

const ICON_PNG: &[u8] = include_bytes!("../assets/google-drive.png");

#[derive(Clone, Copy, Default)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI {
    pub fn contains(self, px: f64, py: f64) -> bool {
        px >= self.x as f64
            && px <= (self.x + self.w) as f64
            && py >= self.y as f64
            && py <= (self.y + self.h) as f64
    }
}

#[derive(Clone, Copy, Default)]
pub struct HitTargets {
    pub open_btn: RectI,
    pub close_btn: RectI,
    pub quit_btn: RectI,
    pub max_scroll: i32,
}

pub struct Renderer {
    font_reg: Option<FontVec>,
    font_bold: Option<FontVec>,
    icon_28: Option<Pixmap>,
}

fn find_font(query: &str, fallbacks: &[&str]) -> Option<FontVec> {
    if let Ok(out) = Command::new("fc-match").args(["-f", "%{file}", query]).output()
        && out.status.success()
    {
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !p.is_empty()
            && let Ok(bytes) = fs::read(&p)
            && let Ok(font) = FontVec::try_from_vec(bytes)
        {
            return Some(font);
        }
    }
    for path in fallbacks {
        if let Ok(bytes) = fs::read(path)
            && let Ok(font) = FontVec::try_from_vec(bytes)
        {
            return Some(font);
        }
    }
    None
}

fn load_icon_28() -> Option<Pixmap> {
    let decoder = png::Decoder::new(Cursor::new(ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let mut full = Pixmap::new(info.width, info.height)?;
    for (px, dst) in src.chunks_exact(4).zip(full.pixels_mut().iter_mut()) {
        if let Some(c) = PremultipliedColorU8::from_rgba(
            ((px[0] as u16 * px[3] as u16) / 255) as u8,
            ((px[1] as u16 * px[3] as u16) / 255) as u8,
            ((px[2] as u16 * px[3] as u16) / 255) as u8,
            px[3],
        ) {
            *dst = c;
        }
    }
    let mut scaled = Pixmap::new(28, 28)?;
    let sx = 28.0 / info.width as f32;
    let sy = 28.0 / info.height as f32;
    scaled.draw_pixmap(
        0,
        0,
        full.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        Transform::from_scale(sx, sy),
        None,
    );
    Some(scaled)
}

impl Renderer {
    pub fn new() -> Self {
        let reg_fallbacks = [
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
        ];
        let bold_fallbacks = [
            "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
        ];
        let font_reg = find_font("sans-serif", &reg_fallbacks);
        let font_bold = find_font("sans-serif:bold", &bold_fallbacks);
        Self {
            font_reg,
            font_bold,
            icon_28: load_icon_28(),
        }
    }

    pub fn render(
        &self,
        state: &MonitorState,
        scroll_y: i32,
        pulse_tick: u32,
        hover_pos: Option<(f64, f64)>,
        out_bgra: &mut Vec<u8>,
    ) -> HitTargets {
        let mut pix = Pixmap::new(WIDTH, HEIGHT).expect("pixmap alloc");
        pix.fill(Color::TRANSPARENT);

        let w = WIDTH as f32;
        let h = HEIGHT as f32;

        // Opaque dark rounded card background
        fill_round_rect(&mut pix, 0.5, 0.5, w - 1.0, h - 1.0, 12.0, rgba(24, 24, 37, 255));

        // Header bar
        let hdr_h = 64.0;
        fill_top_round_rect(&mut pix, 1.0, 1.0, w - 2.0, hdr_h, 11.0, rgba(30, 30, 46, 255));
        fill_rect(&mut pix, 1.0, hdr_h, w - 2.0, 1.0, rgba(255, 255, 255, 28));

        // Footer bar
        let ftr_h = 42.0;
        let ftr_y = h - ftr_h - 1.0;
        fill_bottom_round_rect(&mut pix, 1.0, ftr_y, w - 2.0, ftr_h, 11.0, rgba(30, 30, 46, 255));
        fill_rect(&mut pix, 1.0, ftr_y, w - 2.0, 1.0, rgba(255, 255, 255, 28));

        // Header icon & title
        if let Some(ico) = &self.icon_28 {
            pix.draw_pixmap(
                14,
                19,
                ico.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        self.draw_text(&mut pix, true, 19.0, 52.0, 29.0, "Google Drive", [255, 255, 255, 255], None);

        let transfers = state.core.transferring.as_deref().unwrap_or(&[]);
        let (status_txt, status_col) = if !state.initialized {
            ("Connecting...".to_string(), [166, 173, 200, 255])
        } else if !state.connected {
            ("Rclone Disconnected".to_string(), [243, 139, 168, 255])
        } else if !transfers.is_empty() || !state.queue.is_empty() {
            (
                format!("Syncing ({} active, {} queued)", transfers.len(), state.queue.len()),
                [166, 227, 161, 255],
            )
        } else {
            ("Active & Synced".to_string(), [166, 227, 161, 255])
        };
        fill_circle(
            &mut pix,
            57.0,
            45.5,
            4.5,
            rgba(status_col[0], status_col[1], status_col[2], status_col[3]),
        );
        self.draw_text(&mut pix, true, 14.5, 67.0, 50.0, &status_txt, status_col, None);

        // Header & footer buttons
        let open_btn = RectI { x: 326, y: 18, w: 62, h: 28 };
        let close_btn = RectI { x: 396, y: 18, w: 30, h: 28 };
        let quit_btn = RectI { x: 336, y: (ftr_y + 7.0) as i32, w: 90, h: 28 };

        self.draw_button(&mut pix, open_btn, "Open", 13.5, 4.8, hover_pos);
        self.draw_button(&mut pix, close_btn, "×", 16.0, 5.5, hover_pos);

        // Stats summary strip
        let summary_y = hdr_h + 12.0;
        let summary_txt = if !state.initialized {
            "Loading stats...".to_string()
        } else if !state.connected {
            "Service not responding. Run: systemctl --user start rclone-gdrive.service".to_string()
        } else {
            let speed = state.core.speed.unwrap_or(0.0) as u64;
            let dc = state.vfs.disk_cache.as_ref();
            let used = dc.and_then(|d| d.bytes_used).unwrap_or(0);
            let files = dc.and_then(|d| d.files).unwrap_or(0);
            let indexed = state
                .vfs
                .metadata_cache
                .as_ref()
                .and_then(|m| m.files)
                .unwrap_or(0);
            format!(
                "Speed: {}/s  |  Cache: {} ({} files)  |  Indexed: {}",
                human_bytes(speed),
                human_bytes(used),
                files,
                indexed
            )
        };
        let summary_lines = self.wrap_text(false, 13.5, &summary_txt, w - 28.0);
        let mut sy = summary_y + 13.0;
        for line in summary_lines.iter().take(2) {
            self.draw_text(&mut pix, false, 13.5, 14.0, sy, line, [186, 194, 222, 255], None);
            sy += 19.0;
        }
        let body_top = (summary_y + (summary_lines.len().min(2) as f32) * 19.0 + 10.0).ceil();
        let body_bottom = ftr_y - 8.0;
        let body_h = (body_bottom - body_top).max(40.0);
        let clip_rect = (10.0, body_top, w - 20.0, body_h);

        // Scrollable content
        let mut cy = body_top - scroll_y as f32;
        let start_y = cy;

        // Section 1: Active Transfers
        self.draw_text(&mut pix, true, 15.0, 14.0, cy + 15.0, "Active Transfers", [137, 180, 250, 255], Some(clip_rect));
        cy += 26.0;
        if !state.connected || transfers.is_empty() {
            self.draw_text(&mut pix, false, 14.0, 14.0, cy + 15.0, "No active transfers.", [166, 173, 200, 255], Some(clip_rect));
            cy += 28.0;
        } else {
            for t in transfers {
                let card_h = 74.0;
                fill_round_rect_clipped(&mut pix, 14.0, cy, w - 32.0, card_h, 8.0, rgba(49, 50, 68, 195), clip_rect);
                let name = self.ellipsize_middle(true, 14.0, t.name.as_deref().unwrap_or("?"), w - 52.0);
                self.draw_text(&mut pix, true, 14.0, 24.0, cy + 20.0, &name, [220, 226, 248, 255], Some(clip_rect));

                // Progress bar
                let bar_x = 24.0;
                let bar_y = cy + 29.0;
                let bar_w = w - 52.0;
                let bar_h = 16.0;
                fill_round_rect_clipped(&mut pix, bar_x, bar_y, bar_w, bar_h, 5.0, rgba(17, 17, 27, 220), clip_rect);

                let size = t.size.unwrap_or(0);
                let done = t.bytes.unwrap_or(0);
                let frac = if size > 0 && done > 0 {
                    (done as f32 / size as f32).clamp(0.0, 1.0)
                } else if let Some(p) = t.percentage {
                    (p as f32 / 100.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if frac > 0.0 {
                    let fw = (bar_w * frac).max(8.0);
                    fill_round_rect_clipped(&mut pix, bar_x, bar_y, fw, bar_h, 5.0, rgba(137, 180, 250, 255), clip_rect);
                } else {
                    let seg_w = 70.0;
                    let travel = bar_w - seg_w;
                    let phase = ((pulse_tick % 20) as f32) / 19.0;
                    let px = bar_x + travel * phase;
                    fill_round_rect_clipped(&mut pix, px, bar_y, seg_w, bar_h, 5.0, rgba(137, 180, 250, 220), clip_rect);
                }
                let pct_txt = if frac > 0.0 {
                    format!("{:.0}%", frac * 100.0)
                } else {
                    "Starting...".into()
                };
                let ptw = self.measure_text(true, 11.5, &pct_txt);
                let ptx = bar_x + (bar_w - ptw) * 0.5;
                self.draw_text(&mut pix, true, 11.5, ptx, bar_y + 12.0, &pct_txt, [255, 255, 255, 255], Some(clip_rect));

                let spd = t.speed.unwrap_or(0.0) as u64;
                let detail = format!(
                    "{} / {}  |  {}/s  |  ETA {}",
                    human_bytes(done),
                    human_bytes(size),
                    human_bytes(spd),
                    human_eta(t.eta)
                );
                let detail = self.ellipsize_end(false, 13.0, &detail, w - 52.0);
                self.draw_text(&mut pix, false, 13.0, 24.0, cy + 63.0, &detail, [186, 194, 222, 255], Some(clip_rect));
                cy += card_h + 8.0;
            }
        }

        // Section 2: Upload Queue
        cy += 6.0;
        self.draw_text(&mut pix, true, 15.0, 14.0, cy + 15.0, "Upload Queue", [137, 180, 250, 255], Some(clip_rect));
        cy += 26.0;
        if !state.connected || state.queue.is_empty() {
            self.draw_text(&mut pix, false, 14.0, 14.0, cy + 15.0, "Upload queue is empty.", [166, 173, 200, 255], Some(clip_rect));
            cy += 28.0;
        } else {
            for q in state.queue.iter().take(20) {
                let card_h = 52.0;
                fill_round_rect_clipped(&mut pix, 14.0, cy, w - 32.0, card_h, 8.0, rgba(49, 50, 68, 195), clip_rect);
                let name = self.ellipsize_middle(true, 14.0, q.name.as_deref().unwrap_or("?"), w - 52.0);
                self.draw_text(&mut pix, true, 14.0, 24.0, cy + 21.0, &name, [220, 226, 248, 255], Some(clip_rect));
                let st = if q.uploading.unwrap_or(false) { "Uploading" } else { "Waiting to upload" };
                let detail = format!("{}  |  {}", st, human_bytes(q.size.unwrap_or(0)));
                self.draw_text(&mut pix, false, 13.0, 24.0, cy + 41.0, &detail, [186, 194, 222, 255], Some(clip_rect));
                cy += card_h + 7.0;
            }
        }

        // Section 3: Recently Completed
        cy += 6.0;
        self.draw_text(&mut pix, true, 15.0, 14.0, cy + 15.0, "Recently Completed", [137, 180, 250, 255], Some(clip_rect));
        cy += 26.0;
        if state.history.is_empty() {
            self.draw_text(&mut pix, false, 14.0, 14.0, cy + 15.0, "No completed files in this session.", [166, 173, 200, 255], Some(clip_rect));
            cy += 28.0;
        } else {
            for h_item in &state.history {
                let card_h = 52.0;
                fill_round_rect_clipped(&mut pix, 14.0, cy, w - 32.0, card_h, 8.0, rgba(49, 50, 68, 195), clip_rect);
                let name = self.ellipsize_middle(true, 14.0, &h_item.name, w - 52.0);
                self.draw_text(&mut pix, true, 14.0, 24.0, cy + 21.0, &name, [220, 226, 248, 255], Some(clip_rect));
                let detail = format!("Done {}  |  {}", h_item.timestamp, human_bytes(h_item.size));
                self.draw_text(&mut pix, false, 13.0, 24.0, cy + 41.0, &detail, [186, 194, 222, 255], Some(clip_rect));
                cy += card_h + 7.0;
            }
        }

        let content_h = (cy - start_y).max(0.0);
        let max_scroll = (content_h - body_h).max(0.0).ceil() as i32;

        // Scrollbar indicator if needed
        if max_scroll > 0 {
            let track_h = body_h - 4.0;
            let thumb_h = ((body_h / content_h) * track_h).clamp(24.0, track_h);
            let ratio = (scroll_y as f32 / max_scroll as f32).clamp(0.0, 1.0);
            let thumb_y = body_top + 2.0 + ratio * (track_h - thumb_h);
            fill_round_rect(&mut pix, w - 9.0, thumb_y, 4.0, thumb_h, 2.0, rgba(137, 180, 250, 140));
        }

        // Footer contents
        self.draw_text(&mut pix, false, 13.0, 14.0, ftr_y + 25.5, "Live rclone monitor", [186, 194, 222, 255], None);
        self.draw_button(&mut pix, quit_btn, "Quit Tray", 13.5, 4.8, hover_pos);

        // Border stroke
        stroke_round_rect(&mut pix, 0.5, 0.5, w - 1.0, h - 1.0, 12.0, rgba(137, 180, 250, 105));

        // Convert premultiplied RGBA -> BGRA for Wayland wl_shm Argb8888 / X11 ZPixmap
        let data = pix.data();
        out_bgra.resize(data.len(), 0);
        for (src, dst) in data.chunks_exact(4).zip(out_bgra.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }

        HitTargets {
            open_btn,
            close_btn,
            quit_btn,
            max_scroll,
        }
    }

    fn draw_button(
        &self,
        pix: &mut Pixmap,
        rect: RectI,
        label: &str,
        font_size: f32,
        baseline_offset: f32,
        hover: Option<(f64, f64)>,
    ) {
        let hovered = hover.is_some_and(|(hx, hy)| rect.contains(hx, hy));
        let col = if hovered {
            rgba(137, 180, 250, 115)
        } else {
            rgba(69, 71, 90, 210)
        };
        fill_round_rect(pix, rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32, 6.0, col);
        let tw = self.measure_text(false, font_size, label);
        let tx = rect.x as f32 + ((rect.w as f32 - tw) * 0.5).max(4.0);
        let ty = rect.y as f32 + rect.h as f32 * 0.5 + baseline_offset;
        self.draw_text(pix, false, font_size, tx, ty, label, [235, 240, 255, 255], None);
    }

    fn measure_text(&self, bold: bool, size: f32, text: &str) -> f32 {
        let font = if bold {
            self.font_bold.as_ref().or(self.font_reg.as_ref())
        } else {
            self.font_reg.as_ref()
        };
        let Some(font) = font else {
            return text.chars().count() as f32 * size * 0.55;
        };
        let scaled = font.as_scaled(PxScale::from(size));
        let mut w = 0.0;
        let mut prev = None;
        for ch in text.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                w += scaled.kern(p, gid);
            }
            w += scaled.h_advance(gid);
            prev = Some(gid);
        }
        w
    }

    fn ellipsize_end(&self, bold: bool, size: f32, text: &str, max_w: f32) -> String {
        if self.measure_text(bold, size, text) <= max_w {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let cand: String = chars[..mid].iter().collect::<String>() + "...";
            if self.measure_text(bold, size, &cand) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        chars[..lo].iter().collect::<String>() + "..."
    }

    fn ellipsize_middle(&self, bold: bool, size: f32, text: &str, max_w: f32) -> String {
        if self.measure_text(bold, size, text) <= max_w {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= 8 {
            return self.ellipsize_end(bold, size, text, max_w);
        }
        let mut lo = 2;
        let mut hi = chars.len() / 2;
        let mut best = "...".to_string();
        while lo <= hi {
            let mid = (lo + hi) / 2;
            let left: String = chars[..mid].iter().collect();
            let right: String = chars[chars.len() - mid..].iter().collect();
            let cand = format!("{}...{}", left, right);
            if self.measure_text(bold, size, &cand) <= max_w {
                best = cand;
                lo = mid + 1;
            } else {
                if mid == 0 {
                    break;
                }
                hi = mid - 1;
            }
        }
        best
    }

    fn wrap_text(&self, bold: bool, size: f32, text: &str, max_w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in text.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", cur, word)
            };
            if self.measure_text(bold, size, &cand) <= max_w || cur.is_empty() {
                cur = cand;
            } else {
                lines.push(cur);
                cur = word.to_string();
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &self,
        pix: &mut Pixmap,
        bold: bool,
        size: f32,
        x: f32,
        baseline_y: f32,
        text: &str,
        color: [u8; 4],
        clip: Option<(f32, f32, f32, f32)>,
    ) {
        let font = if bold {
            self.font_bold.as_ref().or(self.font_reg.as_ref())
        } else {
            self.font_reg.as_ref()
        };
        let Some(font) = font else { return; };
        let scaled = font.as_scaled(PxScale::from(size));
        let pw = pix.width() as i32;
        let ph = pix.height() as i32;
        let (cx0, cy0, cx1, cy1) = match clip {
            Some((rx, ry, rw, rh)) => (rx.floor() as i32, ry.floor() as i32, (rx + rw).ceil() as i32, (ry + rh).ceil() as i32),
            None => (0, 0, pw, ph),
        };
        let pixels = pix.pixels_mut();
        let mut cursor_x = x;
        let mut prev = None;
        for ch in text.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                cursor_x += scaled.kern(p, gid);
            }
            let glyph = gid.with_scale_and_position(PxScale::from(size), ab_glyph::point(cursor_x, baseline_y));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                let bx = bounds.min.x.floor() as i32;
                let by = bounds.min.y.floor() as i32;
                outlined.draw(|gx, gy, cov| {
                    let px = bx + gx as i32;
                    let py = by + gy as i32;
                    if px < cx0 || px >= cx1 || py < cy0 || py >= cy1 || px < 0 || px >= pw || py < 0 || py >= ph {
                        return;
                    }
                    let a = ((cov * color[3] as f32).clamp(0.0, 255.0)) as u16;
                    if a == 0 {
                        return;
                    }
                    let idx = (py * pw + px) as usize;
                    let dst = pixels[idx];
                    let inv = 255 - a;
                    let sr = (color[0] as u16 * a) / 255;
                    let sg = (color[1] as u16 * a) / 255;
                    let sb = (color[2] as u16 * a) / 255;
                    let nr = (sr + (dst.red() as u16 * inv) / 255).min(255) as u8;
                    let ng = (sg + (dst.green() as u16 * inv) / 255).min(255) as u8;
                    let nb = (sb + (dst.blue() as u16 * inv) / 255).min(255) as u8;
                    let na = (a + (dst.alpha() as u16 * inv) / 255).min(255) as u8;
                    if let Some(c) = PremultipliedColorU8::from_rgba(nr, ng, nb, na) {
                        pixels[idx] = c;
                    }
                });
            }
            cursor_x += scaled.h_advance(gid);
            prev = Some(gid);
        }
    }
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

fn fill_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, col: Color) {
    let Some(rect) = Rect::from_xywh(x, y, w, h) else { return; };
    let mut paint = Paint::default();
    paint.set_color(col);
    pix.fill_rect(rect, &paint, Transform::identity(), None);
}

fn fill_circle(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, col: Color) {
    let Some(path) = PathBuilder::from_circle(cx, cy, r) else { return; };
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = 0.5522848 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn top_round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h);
    let k = 0.5522848 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn bottom_round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h);
    let k = 0.5522848 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.close();
    pb.finish()
}

fn fill_round_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    let Some(path) = round_rect_path(x, y, w, h, r) else { return; };
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn fill_round_rect_clipped(
    pix: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    col: Color,
    clip: (f32, f32, f32, f32),
) {
    let (cx, cy, cw, ch) = clip;
    if y + h <= cy || y >= cy + ch || x + w <= cx || x >= cx + cw {
        return;
    }
    let Some(path) = round_rect_path(x, y, w, h, r) else { return; };
    let mut mask = tiny_skia::Mask::new(pix.width(), pix.height()).unwrap();
    if let Some(clip_path) = Rect::from_xywh(cx, cy, cw, ch).map(PathBuilder::from_rect) {
        mask.fill_path(&clip_path, FillRule::Winding, false, Transform::identity());
    }
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), Some(&mask));
}

fn fill_top_round_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    let Some(path) = top_round_rect_path(x, y, w, h, r) else { return; };
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn fill_bottom_round_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    let Some(path) = bottom_round_rect_path(x, y, w, h, r) else { return; };
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn stroke_round_rect(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    let Some(path) = round_rect_path(x, y, w, h, r) else { return; };
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke {
        width: 1.0,
        ..Default::default()
    };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}
