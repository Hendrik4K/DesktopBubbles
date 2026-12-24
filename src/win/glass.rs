//! Liquid Glass und Milchglas: dieselben Formeln wie im Original, auf mehreren Kernen.
use super::gfx::{Pixels, Rgba};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub radius: f64,
    pub scale: f64,
    pub dark: bool,
    pub tint: Rgba,
    pub tint_amount: f64,
    pub strength: f64,
}
/// Weichgezeichneter Hintergrund; x und y sind seine Lage auf dem Bildschirm.
#[derive(Clone, Default)]
pub struct Backdrop {
    pub pixels: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub x: f64,
    pub y: f64,
}
const LIGHT: (f64, f64) = (-0.6, -0.8);

fn cores() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(4, |n| n.get()).min(8))
}
/// Teilt Zeilen in Streifen auf mehrere Kerne auf; kleine Flächen bleiben auf einem.
fn stripes(data: &mut [u8], row: usize, work: usize, body: impl Fn(usize, &mut [u8]) + Sync) {
    let rows = data.len() / row.max(1);
    let parts = if work < 24_000 { 1 } else { cores().min(rows.max(1)) };
    if parts <= 1 {
        return body(0, data);
    }
    let step = rows.div_ceil(parts);
    std::thread::scope(|s| {
        let mut chunks = data.chunks_mut(step * row).enumerate();
        let first = chunks.next();
        for (i, chunk) in chunks {
            let body = &body;
            s.spawn(move || body(i * step, chunk));
        }
        if let Some((_, chunk)) = first {
            body(0, chunk);
        }
    });
}

pub fn prepare(background: &Pixels, scale: f64, x: f64, y: f64) -> Backdrop {
    let mut p = background.data.clone();
    let radius = ((1.6 * scale).round_ties_even() as usize).max(1);
    for _ in 0..2 {
        blur(&mut p, background.width, background.height, radius);
    }
    Backdrop { pixels: p, width: background.width, height: background.height, x, y }
}
/// Ein Kastenfilter waagerecht und senkrecht, ganzzahlig abgeschnitten wie im Original
pub fn blur(p: &mut [u8], width: usize, height: usize, radius: usize) {
    if width == 0 || height == 0 {
        return;
    }
    let span = (radius * 2 + 1) as u32;
    stripes(p, width * 4, width * height, |_, rows| {
        let mut buffer = vec![0u8; width * 4];
        for row in rows.chunks_exact_mut(width * 4) {
            buffer.copy_from_slice(row);
            for c in 0..4 {
                let at = |i: isize| buffer[i.clamp(0, width as isize - 1) as usize * 4 + c] as u32;
                let r = radius as isize;
                let mut sum: u32 = (-r..=r).map(at).sum();
                for i in 0..width as isize {
                    row[i as usize * 4 + c] = (sum / span) as u8;
                    sum = sum + at(i + r + 1) - at(i - r);
                }
            }
        }
    });
    // Senkrecht zeilenweise mit laufenden Spaltensummen: gleiches Ergebnis, speicherfreundlich
    let source = p.to_vec();
    let line = width * 4;
    stripes(p, line, width * height, |start, rows| {
        let r = radius as isize;
        let row = |y: isize| &source[y.clamp(0, height as isize - 1) as usize * line..][..line];
        let mut sums = vec![0u32; line];
        for k in -r..=r {
            for (s, v) in sums.iter_mut().zip(row(start as isize + k)) {
                *s += *v as u32;
            }
        }
        for (i, out) in rows.chunks_exact_mut(line).enumerate() {
            let y = (start + i) as isize;
            let (next, last) = (row(y + r + 1), row(y - r));
            for x in 0..line {
                out[x] = (sums[x] / span) as u8;
                sums[x] = sums[x] + next[x] as u32 - last[x] as u32;
            }
        }
    });
}
/// Milchglas: drei Kastenfilter nähern eine Gaußkurve mit Sigma = Radius / 3 an.
pub fn soften(source: &Pixels, radius: f64) -> Pixels {
    let sigma = radius / 3.;
    let size = ((((4. * sigma * sigma + 1.).sqrt() - 1.) / 2.).round_ties_even() as usize).max(1);
    let mut out = source.clone();
    for _ in 0..3 {
        blur(&mut out.data, source.width, source.height, size);
    }
    out
}

fn distance(x: f64, y: f64, hx: f64, hy: f64, r: f64) -> f64 {
    let (qx, qy) = (x.abs() - (hx - r), y.abs() - (hy - r));
    let (ox, oy) = (qx.max(0.), qy.max(0.));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.) - r
}
fn normal(x: f64, y: f64, hx: f64, hy: f64, r: f64) -> (f64, f64) {
    let (qx, qy) = (x.abs() - (hx - r), y.abs() - (hy - r));
    let (nx, ny) = if qx > 0. && qy > 0. {
        let l = (qx * qx + qy * qy).sqrt();
        (qx / l, qy / l)
    } else if qx > qy {
        (1., 0.)
    } else {
        (0., 1.)
    };
    (if x < 0. { -nx } else { nx }, if y < 0. { -ny } else { ny })
}
/// Zweilinear abgetastete Farbe (b, g, r)
#[inline]
fn sample(b: &Backdrop, x: f64, y: f64) -> [f64; 3] {
    let x = (x - 0.5).clamp(0., b.width as f64 - 1.);
    let y = (y - 0.5).clamp(0., b.height as f64 - 1.);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(b.width - 1), (y0 + 1).min(b.height - 1));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let px = |x: usize, y: usize| &b.pixels[(y * b.width + x) * 4..][..3];
    let (a, c, d, e) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
    let (w00, w10, w01, w11) = ((1. - fx) * (1. - fy), fx * (1. - fy), (1. - fx) * fy, fx * fy);
    std::array::from_fn(|i| a[i] as f64 * w00 + c[i] as f64 * w10 + d[i] as f64 * w01 + e[i] as f64 * w11)
}

/// Linse mit der linken oberen Ecke bei (left, top) im Hintergrund. Unter 1 rechnet `resolution` gröber.
pub fn render(b: &Backdrop, left: f64, top: f64, w: usize, h: usize, o: &Options, resolution: f64) -> Pixels {
    if w == 0 || h == 0 || b.width == 0 || b.height == 0 {
        return Pixels::default();
    }
    let resolution = resolution.clamp(0.1, 1.);
    let ow = ((w as f64 * resolution).ceil() as usize).max(1);
    let oh = ((h as f64 * resolution).ceil() as usize).max(1);
    let (step, step_y) = (w as f64 / ow as f64, h as f64 / oh as f64);
    let (hx, hy) = (w as f64 / 2., h as f64 / 2.);
    let radius = o.radius.clamp(0., hx.min(hy));
    let strength = o.strength.clamp(0., 1.);
    let bezel = (w.min(h) as f64 * (0.1 + 0.24 * strength)).clamp(5. * o.scale, 40. * o.scale);
    let split = 0.03 + 0.09 * strength;
    let shape = radius.max(bezel).min(hx.min(hy));
    let reach = (bezel * (0.5 + 0.9 * strength)).min(34.);
    let rim = 1.3 * o.scale;
    let tint = o.tint_amount.clamp(0., 1.);
    let color = [o.tint.b as f64, o.tint.g as f64, o.tint.r as f64];
    let dark = o.dark;
    let mut out = Pixels::new(ow, oh);
    stripes(&mut out.data, ow * 4, ow * oh * 4, |start, rows| {
        for (i, row) in rows.chunks_exact_mut(ow * 4).enumerate() {
            let y = ((start + i) as f64 + 0.5) * step_y;
            let cy = y - hy;
            for (ox, px) in row.chunks_exact_mut(4).enumerate() {
                let x = (ox as f64 + 0.5) * step;
                let cx = x - hx;
                let inside = -distance(cx, cy, hx, hy, radius);
                let alpha = (inside / step + 0.5).clamp(0., 1.);
                if alpha <= 0. {
                    continue;
                }
                let depth = -distance(cx, cy, hx, hy, shape);
                let (nx, ny) = normal(cx, cy, hx, hy, shape);
                // Gewölbter Rand: außen am stärksten, hinter der Fase nichts mehr
                let u = (depth / bezel).clamp(0., 1.);
                let shift = reach * (1. - u) * (1. - u) * (1. - u);
                let (sx, sy) = (left + x, top + y);
                let mut c = if shift == 0. {
                    sample(b, sx, sy)
                } else {
                    let at = |k: f64| sample(b, sx + nx * shift * k, sy + ny * shift * k);
                    [at(1. - split)[0], at(1.)[1], at(1. + split)[2]]
                };
                let luma = 0.299 * c[2] + 0.587 * c[1] + 0.114 * c[0];
                for (k, v) in c.iter_mut().enumerate() {
                    *v = luma + (*v - luma) * 1.3;
                    *v = if dark { *v * if k == 0 { 0.82 } else { 0.8 } } else { *v * 0.86 + 255. * 0.14 };
                    *v += (color[k] - *v) * tint;
                }
                let facing = nx * LIGHT.0 + ny * LIGHT.1;
                let rim_depth = inside.max(0.) / rim.max(step);
                let (front, back) = (facing.max(0.), (-facing).max(0.));
                let specular = if rim_depth > 12. { 0. } else { (-rim_depth).exp() * (0.22 + 0.78 * front * front + 0.45 * back * back) };
                let glow = (1. - u) * (1. - u) * if dark { 0.07 } else { 0.12 };
                let light = (specular * if dark { 0.7 } else { 0.9 } + glow).min(1.);
                for k in 0..3 {
                    let v = c[k] + (255. - c[k]) * light;
                    px[k] = (v * alpha).round_ties_even().clamp(0., 255.) as u8;
                }
                px[3] = (255. * alpha).round_ties_even() as u8;
            }
        }
    });
    out
}

pub const PURE_OPACITY: f64 = 0.35;
/// Deckkraft der Linse und der milchigen Schicht darüber für den gemeinsamen Transparenzregler
pub fn material(opacity: f64) -> (f64, f64) {
    ((opacity / PURE_OPACITY).clamp(0., 1.), ((opacity - PURE_OPACITY) / (0.95 - PURE_OPACITY)).clamp(0., 1.) * 0.78)
}
pub fn milk(dark: bool) -> Rgba {
    if dark { Rgba::argb(0xFF262B34) } else { Rgba::argb(0xFFF4F6FA) }
}
