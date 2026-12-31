//! Software renderer: premultiplied BGRA canvas, anti-aliased shapes, GDI text.
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;

pub type Rgb = [f32; 3];
pub const WHITE: Rgb = [244.0, 245.0, 250.0];
pub const GRAY: Rgb = [140.0, 143.0, 158.0];
pub const CYAN: Rgb = [84.0, 214.0, 255.0];
pub const VIOLET: Rgb = [164.0, 122.0, 255.0];
pub const GREEN: Rgb = [84.0, 222.0, 140.0];

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Signed distance to a rounded rectangle (negative = inside).
pub fn sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let qx = (px - x - w / 2.0).abs() - w / 2.0 + r;
    let qy = (py - y - h / 2.0).abs() - h / 2.0 + r;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    len: usize,
}

impl Surface {
    unsafe fn new(w: i32, h: i32) -> Surface {
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .expect("could not create drawing surface");
        let old = SelectObject(dc, bmp);
        Surface {
            dc,
            bmp,
            old,
            bits: bits.cast(),
            len: (w * h) as usize,
        }
    }
    fn px(&mut self) -> &mut [u32] {
        // SAFETY: the DIB section holds exactly `len` 32-bit pixels while `self` lives.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy)]
pub enum Font {
    Small,
    Body,
    Title,
    Clock,
}
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

fn blend(dst: &mut u32, c: Rgb, a: f32) {
    if a <= 0.003 {
        return;
    }
    let a = a.min(1.0);
    let d = *dst;
    let inv = 1.0 - a;
    let ch = |shift: u32, src: f32| {
        (((src * a + ((d >> shift) & 255) as f32 * inv) + 0.5) as u32).min(255) << shift
    };
    *dst = ch(0, c[2]) | ch(8, c[1]) | ch(16, c[0]) | ch(24, 255.0);
}

// Text is drawn this many times larger and then averaged down. At small sizes
// Windows otherwise snaps each letter to whole pixels, which makes uneven spacing.
const SS: i32 = 3;
/// Tallest text box, in logical units.
const TEXT_ROWS: f32 = 96.0;

pub struct Canvas {
    main: Surface,
    mask: Surface,
    fonts: [HFONT; 4],
    pub w: i32,
    pub h: i32,
    pub s: f32,
    pub theme: [Rgb; 2],
    zoomed: [HFONT; 4],
    zoom: f32,
    k: f32,
}

fn make_fonts(s: f32) -> [HFONT; 4] {
    let s = s * SS as f32;
    let face = wide("Segoe UI");
    let font = |px: f32, weight: i32| unsafe {
        CreateFontW(
            -((px * s).round() as i32), 0, 0, 0, weight, 0, 0, 0,
            DEFAULT_CHARSET.0 as u32, OUT_DEFAULT_PRECIS.0 as u32, CLIP_DEFAULT_PRECIS.0 as u32,
            ANTIALIASED_QUALITY.0 as u32, 0, PCWSTR(face.as_ptr()),
        )
    };
    [font(11.5, 400), font(13.5, 600), font(16.0, 600), font(26.0, 600)]
}

impl Canvas {
    pub fn new(lw: f32, lh: f32, s: f32) -> Canvas {
        let (w, h) = ((lw * s).ceil() as i32, (lh * s).ceil() as i32);
        unsafe {
            let main = Surface::new(w, h);
            let mask = Surface::new(w * SS, (TEXT_ROWS * s).ceil() as i32 * SS);
            SetBkMode(mask.dc, TRANSPARENT);
            SetTextColor(mask.dc, COLORREF(0x00FF_FFFF));
            Canvas {
                main,
                mask,
                fonts: make_fonts(s),
                zoomed: make_fonts(s),
                zoom: 1.0,
                k: 1.0,
                w,
                h,
                s,
                theme: [CYAN, VIOLET],
            }
        }
    }
    /// Scales everything drawn next by `k`, around the top centre of the canvas.
    pub fn set_zoom(&mut self, k: f32) {
        self.k = k;
        if k != 1.0 && k != self.zoom {
            for f in self.zoomed {
                unsafe {
                    let _ = DeleteObject(f);
                }
            }
            self.zoomed = make_fonts(self.s * k);
            self.zoom = k;
        }
    }
    /// Device position of a logical point.
    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        let mid = self.w as f32 / 2.0;
        (mid + (x * self.s - mid) * self.k, y * self.s * self.k)
    }
    pub fn dc(&self) -> HDC {
        self.main.dc
    }
    pub fn clear(&mut self) {
        self.main.px().fill(0);
    }

    fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> (i32, i32, i32, i32) {
        let (a, b) = (self.map(x, y), self.map(x + w, y + h));
        (
            (a.0.floor() as i32 - 1).max(0),
            (a.1.floor() as i32 - 1).max(0),
            (b.0.ceil() as i32 + 1).min(self.w),
            (b.1.ceil() as i32 + 1).min(self.h),
        )
    }

    /// Runs `f(logical_x, logical_y)` over a logical rectangle and blends the result.
    fn shade(&mut self, x: f32, y: f32, w: f32, h: f32, mut f: impl FnMut(f32, f32) -> (Rgb, f32)) {
        let (x0, y0, x1, y1) = self.bounds(x, y, w, h);
        let (unit, mid, cw) = (self.s * self.k, self.w as f32 / 2.0, self.w);
        let origin = mid / self.s;
        let px = self.main.px();
        for j in y0..y1 {
            for i in x0..x1 {
                let (c, a) = f(origin + (i as f32 + 0.5 - mid) / unit, (j as f32 + 0.5) / unit);
                blend(&mut px[(j * cw + i) as usize], c, a);
            }
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
        if a <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let s = self.s * self.k;
        self.shade(x, y, w, h, |px, py| {
            (
                c,
                a * (0.5 - sdf(px, py, x, y, w, h, r) * s).clamp(0.0, 1.0),
            )
        });
    }

    /// Line graph of 0..100 values (newest on the right) with a fading area and grid.
    pub fn graph(&mut self, values: &[f32], x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        for i in 0..3 {
            self.rect(x, y + h * i as f32 / 2.0, w, 0.7, 0.0, WHITE, 0.09 * a);
        }
        if values.len() < 2 {
            return;
        }
        let step = w / 59.0;
        let first = x + w - step * (values.len() - 1) as f32;
        let at = |i: usize| y + h * (1.0 - values[i].clamp(0.0, 100.0) / 100.0);
        self.shade(x, y, w, h, |px, py| {
            if px < first {
                return (c, 0.0);
            }
            let t = (px - first) / step;
            let i = (t as usize).min(values.len() - 2);
            let top = at(i) + (at(i + 1) - at(i)) * (t - i as f32).clamp(0.0, 1.0);
            (
                c,
                if py >= top {
                    0.45 * a * (1.0 - (py - top) / h).max(0.0)
                } else {
                    0.0
                },
            )
        });
        for i in 0..values.len() - 1 {
            let px = first + step * i as f32;
            self.line(px, at(i), px + step, at(i + 1), 1.6, c, a);
        }
    }

    /// Horizontal theme-gradient rounded bar.
    pub fn gradient(&mut self, x: f32, y: f32, w: f32, h: f32, a: f32) {
        if a <= 0.0 || w <= 0.0 {
            return;
        }
        let s = self.s * self.k;
        let [t0, t1] = self.theme;
        self.shade(x, y, w, h, |px, py| {
            (
                mix(t0, t1, ((px - x) / w).clamp(0.0, 1.0)),
                a * (0.5 - sdf(px, py, x, y, w, h, h / 2.0) * s).clamp(0.0, 1.0),
            )
        });
    }

    /// The island body: soft shadow, dark gradient surface and hairline edge.
    pub fn panel(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, glow: f32) {
        let s = self.s * self.k;
        self.shade(x - 14.0, y - 14.0, w + 28.0, h + 32.0, |px, py| {
            let d = sdf(px, py, x, y, w, h, r) * s;
            if d < -2.0 {
                return ([0.0; 3], 0.0);
            }
            let t = (1.0 - sdf(px, py, x, y + 4.0, w, h, r) / 14.0).clamp(0.0, 1.0);
            ([0.0; 3], 0.30 * t * t)
        });
        let [t0, t1] = self.theme;
        if glow > 0.0 {
            self.shade(x - 16.0, y - 16.0, w + 32.0, h + 32.0, |px, py| {
                let d = sdf(px, py, x, y, w, h, r);
                if !(0.0..16.0).contains(&d) {
                    return (t0, 0.0);
                }
                (
                    mix(t0, t1, ((px - x) / w).clamp(0.0, 1.0)),
                    glow * (1.0 - d / 16.0).powi(2),
                )
            });
        }
        self.shade(x, y, w, h, |px, py| {
            let d = sdf(px, py, x, y, w, h, r) * s;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let t = ((py - y) / h).clamp(0.0, 1.0);
            let body = mix([17.0, 16.0, 23.0], [8.0, 8.0, 12.0], t);
            let edge = (1.0 - (d + 1.0).abs()).clamp(0.0, 1.0);
            let rim = mix(
                [92.0, 86.0, 112.0],
                mix(t0, t1, ((px - x) / w).clamp(0.0, 1.0)),
                0.25,
            );
            (mix(body, rim, edge * 0.85), cover * 0.95)
        });
    }

    /// Glowing progress ring around the island (Focus Mode).
    pub fn halo(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, progress: f32, a: f32) {
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let [t0, t1] = self.theme;
        self.shade(x - 5.0, y - 5.0, w + 10.0, h + 10.0, |px, py| {
            let d = sdf(px, py, x, y, w, h, r);
            if !(-5.0..=4.0).contains(&d) {
                return (CYAN, 0.0);
            }
            let t = (((px - cx) / w).atan2(-(py - cy) / h) / std::f32::consts::TAU).rem_euclid(1.0);
            if t > progress {
                return (CYAN, 0.0);
            }
            let e = (d + 1.0).abs();
            let line = (1.5 - e).clamp(0.0, 1.0);
            let glow = (1.0 - e / 4.0).max(0.0).powi(2) * 0.4;
            (mix(t0, t1, t), a * line.max(glow))
        });
    }

    /// Circular progress, clockwise from the top, in the theme colours.
    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32, progress: f32, a: f32) {
        if a <= 0.0 {
            return;
        }
        let s = self.s * self.k;
        let [t0, t1] = self.theme;
        let outer = radius + width;
        self.shade(
            cx - outer,
            cy - outer,
            outer * 2.0,
            outer * 2.0,
            |px, py| {
                let (dx, dy) = (px - cx, py - cy);
                let off = ((dx * dx + dy * dy).sqrt() - radius).abs() - width / 2.0;
                let cover = (0.5 - off * s).clamp(0.0, 1.0);
                let t = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
                if t <= progress {
                    (mix(t0, t1, t), a * cover)
                } else {
                    (WHITE, 0.10 * a * cover)
                }
            },
        );
    }

    /// Thick line with round caps.
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let s = self.s * self.k;
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len2 = (dx * dx + dy * dy).max(0.0001);
        self.shade(
            x1.min(x2) - width,
            y1.min(y2) - width,
            dx.abs() + width * 2.0,
            dy.abs() + width * 2.0,
            |px, py| {
                let t = (((px - x1) * dx + (py - y1) * dy) / len2).clamp(0.0, 1.0);
                let d =
                    ((px - x1 - dx * t).powi(2) + (py - y1 - dy * t).powi(2)).sqrt() - width / 2.0;
                (c, a * (0.5 - d * s).clamp(0.0, 1.0))
            },
        );
    }

    /// Filled triangle; points must be clockwise on screen.
    pub fn triangle(&mut self, p: [(f32, f32); 3], c: Rgb, a: f32) {
        if a <= 0.0 {
            return;
        }
        let s = self.s * self.k;
        let min = (
            p[0].0.min(p[1].0).min(p[2].0),
            p[0].1.min(p[1].1).min(p[2].1),
        );
        let max = (
            p[0].0.max(p[1].0).max(p[2].0),
            p[0].1.max(p[1].1).max(p[2].1),
        );
        self.shade(min.0, min.1, max.0 - min.0, max.1 - min.1, |px, py| {
            let mut d = f32::MIN;
            for i in 0..3 {
                let (q, n) = (p[i], p[(i + 1) % 3]);
                let (ex, ey) = (n.0 - q.0, n.1 - q.1);
                d = d.max(((px - q.0) * ey - (py - q.1) * ex) / (ex * ex + ey * ey).sqrt());
            }
            (c, a * (0.5 - d * s).clamp(0.0, 1.0))
        });
    }

    /// Square BGRA image (`side` x `side` pixels) drawn into a rounded square.
    pub fn image(&mut self, pixels: &[u8], side: usize, x: f32, y: f32, size: f32, r: f32, a: f32) {
        if a <= 0.0 || side == 0 || pixels.len() < side * side * 4 {
            return;
        }
        let s = self.s * self.k;
        self.shade(x, y, size, size, |px, py| {
            let cover = (0.5 - sdf(px, py, x, y, size, size, r) * s).clamp(0.0, 1.0);
            if cover <= 0.0 {
                return (WHITE, 0.0);
            }
            let u = (((px - x) / size * side as f32) as usize).min(side - 1);
            let v = (((py - y) / size * side as f32) as usize).min(side - 1);
            let p = &pixels[(v * side + u) * 4..];
            let alpha = p[3] as f32 / 255.0;
            let un = if alpha > 0.0 { 1.0 / alpha } else { 0.0 };
            (
                [p[2] as f32 * un, p[1] as f32 * un, p[0] as f32 * un],
                alpha * cover * a,
            )
        });
    }

    /// One line of text, ellipsised, vertically centred in the box.
    pub fn text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        font: Font,
        align: Align,
        c: Rgb,
        a: f32,
    ) {
        if a <= 0.01 || text.is_empty() || w <= 1.0 {
            return;
        }
        let (a0, a1) = (self.map(x, y), self.map(x + w, y + h));
        let (left, mut top) = (a0.0.round() as i32, a0.1.round() as i32);
        let (right, bottom) = (a1.0.round() as i32, a1.1.round() as i32);
        // The box as it fits in the mask; a very tall one keeps the same centre.
        let rows = (TEXT_ROWS * self.s).ceil() as i32;
        let (bw, bh) = ((right - left).min(self.w), (bottom - top).min(rows));
        top += (bottom - top - bh) / 2;
        let (x0, y0, x1, y1) = (
            left.max(0),
            top.max(0),
            (left + bw).min(self.w),
            (top + bh).min(self.h),
        );
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let stride = (self.w * SS) as usize;
        for j in 0..(bh * SS) as usize {
            self.mask.px()[j * stride..j * stride + (bw * SS) as usize].fill(0);
        }
        let mut t: Vec<u16> = text.encode_utf16().collect();
        let align = match align {
            Align::Left => DT_LEFT,
            Align::Center => DT_CENTER,
            Align::Right => DT_RIGHT,
        };
        let mut r = RECT { left: 0, top: 0, right: bw * SS, bottom: bh * SS };
        unsafe {
            SelectObject(self.mask.dc, if self.k == 1.0 { self.fonts[font as usize] } else { self.zoomed[font as usize] });
            DrawTextW(
                self.mask.dc,
                &mut t,
                &mut r,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
            let _ = GdiFlush();
        }
        let cw = self.w;
        for j in y0..y1 {
            for i in x0..x1 {
                let (mx, my) = (((i - left) * SS) as usize, ((j - top) * SS) as usize);
                let mask = self.mask.px();
                let mut sum = 0;
                for row in my..my + SS as usize {
                    let line = &mask[row * stride + mx..row * stride + mx + SS as usize];
                    sum += line.iter().map(|p| p & 255).sum::<u32>();
                }
                if sum == 0 {
                    continue;
                }
                // A slight boost keeps thin light strokes from looking faint.
                let cover = (sum as f32 / (255 * SS * SS) as f32).powf(0.85);
                blend(&mut self.main.px()[(j * cw + i) as usize], c, cover * a);
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        for f in self.fonts.into_iter().chain(self.zoomed) {
            unsafe {
                let _ = DeleteObject(f);
            }
        }
    }
}
