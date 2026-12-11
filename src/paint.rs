//! Small software rasterizer used to draw the WinrarX toolbar icons, list icons
//! and application icon at run time. Everything is drawn from primitives so the
//! executable has no external image dependencies.

pub type Rgba = [u8; 4];

pub struct Canvas {
    hi: usize,
    scale: f32,
    /// Premultiplied f32 RGBA, top-left origin.
    buf: Vec<[f32; 4]>,
}

impl Canvas {
    /// `out` is the final icon size in pixels (16 or 32). The logical drawing
    /// coordinate system is always 32x32, so icons share one set of shapes.
    pub fn new(out: usize) -> Self {
        Self::with_design(out, 32.0)
    }

    /// Same as [`Canvas::new`] but with an explicit logical coordinate space.
    /// The 16x16 list icons are drawn in a 16-unit space and scaled up to fill
    /// the cell.
    pub fn with_design(out: usize, design: f32) -> Self {
        let hi = out * 4;
        Canvas { hi, scale: hi as f32 / design, buf: vec![[0.0; 4]; hi * hi] }
    }

    #[inline]
    fn put(&mut self, x: usize, y: usize, c: Rgba) {
        let a = c[3] as f32 / 255.0;
        if a <= 0.0 {
            return;
        }
        let d = &mut self.buf[y * self.hi + x];
        let inv = 1.0 - a;
        d[0] = c[0] as f32 * a + d[0] * inv;
        d[1] = c[1] as f32 * a + d[1] * inv;
        d[2] = c[2] as f32 * a + d[2] * inv;
        d[3] = a + d[3] * inv;
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        let s = self.scale;
        let x0 = (x * s).floor().max(0.0) as usize;
        let y0 = (y * s).floor().max(0.0) as usize;
        let x1 = ((x + w) * s).ceil().min(self.hi as f32) as usize;
        let y1 = ((y + h) * s).ceil().min(self.hi as f32) as usize;
        for py in y0..y1 {
            for px in x0..x1 {
                self.put(px, py, c);
            }
        }
    }

    pub fn fill_round_rect_gradient(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        top: Rgba,
        bottom: Rgba,
    ) {
        let s = self.scale;
        for py in 0..self.hi {
            let ly = (py as f32 + 0.5) / s;
            if ly < y || ly > y + h {
                continue;
            }
            let t = ((ly - y) / h).clamp(0.0, 1.0);
            let col = lerp_rgba(top, bottom, t);
            for px in 0..self.hi {
                let lx = (px as f32 + 0.5) / s;
                if in_round_rect(lx, ly, x, y, w, h, r) {
                    self.put(px, py, col);
                }
            }
        }
    }

    pub fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
        self.fill_round_rect_gradient(x, y, w, h, r, c, c);
    }

    pub fn stroke_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Rgba) {
        self.fill_round_rect(x, y, w, h, r, c);
        let i = t;
        self.fill_round_rect_gradient(x + i, y + i, w - 2.0 * i, h - 2.0 * i, (r - i).max(0.0), c, c);
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgba) {
        let s = self.scale;
        let x0 = ((cx - r) * s).floor().max(0.0) as usize;
        let y0 = ((cy - r) * s).floor().max(0.0) as usize;
        let x1 = ((cx + r) * s).ceil().min(self.hi as f32) as usize;
        let y1 = ((cy + r) * s).ceil().min(self.hi as f32) as usize;
        for py in y0..y1 {
            for px in x0..x1 {
                let lx = (px as f32 + 0.5) / s;
                let ly = (py as f32 + 0.5) / s;
                if (lx - cx).powi(2) + (ly - cy).powi(2) <= r * r {
                    self.put(px, py, c);
                }
            }
        }
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: Rgba) {
        let s = self.scale;
        let x0 = ((cx - r - width) * s).floor().max(0.0) as usize;
        let y0 = ((cy - r - width) * s).floor().max(0.0) as usize;
        let x1 = ((cx + r + width) * s).ceil().min(self.hi as f32) as usize;
        let y1 = ((cy + r + width) * s).ceil().min(self.hi as f32) as usize;
        for py in y0..y1 {
            for px in x0..x1 {
                let lx = (px as f32 + 0.5) / s;
                let ly = (py as f32 + 0.5) / s;
                let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt();
                if (d - r).abs() <= width * 0.5 {
                    self.put(px, py, c);
                }
            }
        }
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Rgba) {
        let s = self.scale;
        let hw = width * 0.5;
        let minx = (x1.min(x2) - hw) * s;
        let maxx = (x1.max(x2) + hw) * s;
        let miny = (y1.min(y2) - hw) * s;
        let maxy = (y1.max(y2) + hw) * s;
        let x0 = minx.floor().max(0.0) as usize;
        let y0 = miny.floor().max(0.0) as usize;
        let xa = maxx.ceil().min(self.hi as f32) as usize;
        let ya = maxy.ceil().min(self.hi as f32) as usize;
        for py in y0..ya {
            for px in x0..xa {
                let lx = (px as f32 + 0.5) / s;
                let ly = (py as f32 + 0.5) / s;
                if dist_to_segment(lx, ly, x1, y1, x2, y2) <= hw {
                    self.put(px, py, c);
                }
            }
        }
    }

    pub fn poly(&mut self, pts: &[(f32, f32)], c: Rgba) {
        let s = self.scale;
        let hp: Vec<(f32, f32)> = pts.iter().map(|p| (p.0 * s, p.1 * s)).collect();
        if hp.len() < 3 {
            return;
        }
        let mut ymin = f32::MAX;
        let mut ymax = f32::MIN;
        for p in &hp {
            ymin = ymin.min(p.1);
            ymax = ymax.max(p.1);
        }
        let y0 = ymin.floor().max(0.0) as usize;
        let y1 = ymax.ceil().min(self.hi as f32) as usize;
        for py in y0..y1 {
            let yc = py as f32 + 0.5;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..hp.len() {
                let (ax, ay) = hp[i];
                let (bx, by) = hp[(i + 1) % hp.len()];
                if (ay <= yc && by > yc) || (by <= yc && ay > yc) {
                    let t = (yc - ay) / (by - ay);
                    xs.push(ax + t * (bx - ax));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mut i = 0;
            while i + 1 < xs.len() {
                let start = xs[i].ceil() as isize;
                let end = xs[i + 1].ceil() as isize;
                for px in start.max(0)..end.min(self.hi as isize) {
                    self.put(px as usize, py, c);
                }
                i += 2;
            }
        }
    }

    /// Downsamples to the requested size, un-premultiplying the result.
    pub fn finish(self, out: usize) -> Vec<u8> {
        let n = 4usize;
        let mut res = vec![0u8; out * out * 4];
        for oy in 0..out {
            for ox in 0..out {
                let mut acc = [0.0f32; 4];
                for dy in 0..n {
                    for dx in 0..n {
                        let sx = ox * n + dx;
                        let sy = oy * n + dy;
                        let p = self.buf[sy * self.hi + sx];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        acc[3] += p[3];
                    }
                }
                let cnt = (n * n) as f32;
                let a = acc[3] / cnt;
                let idx = (oy * out + ox) * 4;
                if a <= 0.0001 {
                    res[idx] = 0;
                    res[idx + 1] = 0;
                    res[idx + 2] = 0;
                    res[idx + 3] = 0;
                } else {
                    res[idx] = (acc[0] / cnt / a).clamp(0.0, 255.0) as u8;
                    res[idx + 1] = (acc[1] / cnt / a).clamp(0.0, 255.0) as u8;
                    res[idx + 2] = (acc[2] / cnt / a).clamp(0.0, 255.0) as u8;
                    res[idx + 3] = (a * 255.0).clamp(0.0, 255.0) as u8;
                }
            }
        }
        res
    }
}

fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let mut out = [0u8; 4];
    for i in 0..4 {
        out[i] = (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    }
    out
}

fn in_round_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    if px < x || px > x + w || py < y || py > y + h {
        return false;
    }
    let r = r.min(w * 0.5).min(h * 0.5);
    let cx = px.clamp(x + r, x + w - r);
    let cy = py.clamp(y + r, y + h - r);
    (px - cx).powi(2) + (py - cy).powi(2) <= r * r
}

fn dist_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len2 = dx * dx + dy * dy;
    if len2 <= f32::EPSILON {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len2).clamp(0.0, 1.0);
    let cx = x1 + t * dx;
    let cy = y1 + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}
