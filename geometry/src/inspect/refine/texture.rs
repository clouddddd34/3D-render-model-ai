use super::Check;
use image::{ImageFormat, ImageReader, RgbImage, RgbaImage, imageops};
use std::{collections::VecDeque, io::Cursor};

pub(super) struct Projection {
    pub png: Vec<u8>,
    pub pixels: Vec<[f32; 3]>,
    pub rear: Vec<bool>,
    pub width: f32,
    pub height: f32,
}

fn decode(bytes: &[u8]) -> Check<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Unknown image")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    Ok(reader
        .decode()
        .map_err(|_| "Cannot decode texture. Use an image up to 8192 pixels per side.")?
        .into_rgba8())
}

fn input(old: &[u8], reference: Option<&[u8]>) -> Check<RgbaImage> {
    if let Some(bytes) = reference {
        let mut im = decode(bytes)?;
        if im.width() < 2 || im.height() < 2 {
            return Err("Reference too small");
        }
        if im.pixels().all(|p| p[3] == 255) {
            crate::matte::remove_uniform_background(&mut im);
        }
        let (mut l, mut t, mut r, mut b) = (im.width(), im.height(), 0, 0);
        for (x, y, p) in im.enumerate_pixels() {
            if p[3] > 100 {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x);
                b = b.max(y);
            }
        }
        if l >= r || t >= b {
            return Err("No foreground for texturing");
        }
        let crop = imageops::crop_imm(&im, l, t, r - l + 1, b - t + 1).to_image();
        let w = crop.width().next_power_of_two().clamp(512, 1024);
        let h = crop.height().next_power_of_two().clamp(512, 1024);
        return Ok(imageops::resize(
            &crop,
            w,
            h,
            imageops::FilterType::CatmullRom,
        ));
    }
    let im = decode(old)?;
    if im.dimensions() != (1024, 512) {
        return Err("Load the original reference to refine this texture.");
    }
    let mut front = imageops::crop_imm(&im, 0, 0, 512, 512).to_image();
    // Legacy padding sometimes spreads a uniform matte across the silhouette.
    // Only mask a repeated edge color when it is dominant along the perimeter.
    let mut perimeter = Vec::new();
    for i in 0..512 {
        for (x, y) in [(0, i), (511, i), (i, 0), (i, 511)] {
            let [r, g, b, _] = front.get_pixel(x, y).0;
            if r.max(g).max(b) - r.min(g).min(b) < 16 {
                perimeter.push(g);
            }
        }
    }
    if perimeter.len() > 1024 {
        perimeter.sort_unstable();
        let grey = perimeter[perimeter.len() / 2];
        let near = |c: u8| c.abs_diff(grey) < 28;
        if grey > 115
            && perimeter.iter().filter(|&&v| near(v)).count() > 1024
            && front.pixels().filter(|p| p[0].abs_diff(p[1]) > 24).count() > 512 * 512 / 20
        {
            for p in front.pixels_mut() {
                if near(p[0]) && near(p[1]) && near(p[2]) {
                    p[3] = 0;
                }
            }
        }
    }
    Ok(front)
}

fn edge(a: [f32; 3], b: [f32; 3], x: f32, y: f32) -> f32 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}

// Orthographic depth test in the same image plane as the worker's input.
fn raster(pixels: &[[f32; 3]], faces: &[[u32; 3]], w: usize, h: usize) -> Vec<f32> {
    let mut depth = vec![f32::NEG_INFINITY; w * h];
    for f in faces {
        let [a, b, c] = f.map(|i| pixels[i as usize]);
        let area = edge(a, b, c[0], c[1]);
        if area.abs() < 1e-7 {
            continue;
        }
        let range = |k: usize, limit: usize| {
            (a[k].min(b[k]).min(c[k]).ceil() as usize)
                ..=(a[k].max(b[k]).max(c[k]) as usize).min(limit - 1)
        };
        for y in range(1, h) {
            for x in range(0, w) {
                let u = edge(b, c, x as f32, y as f32) / area;
                let v = edge(c, a, x as f32, y as f32) / area;
                let t = 1. - u - v;
                if u.min(v).min(t) >= -1e-5 {
                    let z = u * a[2] + v * b[2] + t * c[2];
                    depth[y * w + x] = depth[y * w + x].max(z);
                }
            }
        }
    }
    depth
}

type Color = [u8; 3];
fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
}

// Grow from interior samples, avoiding the alpha fringe. Never average across
// atlas halves or use the left/right image border as a back color estimate.
fn pad(colors: &mut [Color], valid: &[bool], w: usize) -> Check<()> {
    let mut seen = valid.to_vec();
    let mut queue = VecDeque::new();
    for (i, &yes) in valid.iter().enumerate() {
        if yes {
            queue.push_back(i);
        }
    }
    if queue.is_empty() {
        return Err("No foreground colors overlap the mesh.");
    }
    while let Some(i) = queue.pop_front() {
        for j in [
            i.wrapping_sub(w),
            i + w,
            if i % w > 0 { i - 1 } else { i },
            if i % w < w - 1 { i + 1 } else { i },
        ] {
            if j < seen.len() && !seen[j] {
                seen[j] = true;
                colors[j] = colors[i];
                queue.push_back(j);
            }
        }
    }
    Ok(())
}

fn atlas(input: &RgbaImage, depth: &[f32]) -> Check<Vec<u8>> {
    let (w, h) = (input.width() as usize, input.height() as usize);
    let mut front: Vec<Color> = input.pixels().map(|p| [p[0], p[1], p[2]]).collect();
    let mut mask = vec![false; w * h];
    let mut valid = vec![false; w * h];
    for (i, p) in input.pixels().enumerate() {
        mask[i] = p[3] >= 200 && depth[i].is_finite();
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            valid[i] = mask[i] && mask[i - 1] && mask[i + 1] && mask[i - w] && mask[i + w];
        }
    }
    if !valid.iter().any(|&x| x) {
        valid.clone_from(&mask);
    }
    pad(&mut front, &valid, w)?;
    let mut rear = vec![[0; 3]; w * h];
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let row = y * w;
            if !mask[row + x] {
                x += 1;
                continue;
            }
            let l = x;
            while x < w && mask[row + x] {
                x += 1;
            }
            let r = x - 1;
            let width = x - l;
            let sample = |right: bool| -> Color {
                let inset = (width / 9).clamp(1, 18).min((width - 1) / 2);
                let n = (width / 14).clamp(1, 10);
                std::array::from_fn(|c| {
                    let mut values = [0u8; 10];
                    for (k, v) in values.iter_mut().take(n).enumerate() {
                        let offset = (inset + k).min(width - 1);
                        *v = front[row + if right { r - offset } else { l + offset }][c];
                    }
                    values[..n].sort_unstable();
                    values[n / 2]
                })
            };
            let a = sample(false);
            let b = sample(true);
            for u in l..=r {
                let t = (u - l) as f32 / (width - 1).max(1) as f32;
                let fade = ((u - l).min(r - u) as f32 / (width as f32 * 0.095).max(2.)).min(1.);
                rear[row + u] = mix(front[row + u], mix(a, b, t), fade);
            }
        }
    }
    pad(&mut rear, &mask, w)?;
    // Suppress scan-line banding on hidden regions. A wider vertical kernel
    // leaves the colors of adjacent, narrow limbs largely independent.
    for (step, rows, cols, radius) in [(w, w, h, h / 64), (1, h, w, w / 170), (w, w, h, h / 80)] {
        let src = rear.clone();
        for row in 0..rows {
            let base = if step == 1 { row * cols } else { row };
            let pixel = |x: usize| src[base + x * step].map(u32::from);
            let mut sum = [0u32; 3];
            for i in 0..radius {
                let p = pixel(i);
                for k in 0..3 {
                    sum[k] += p[k];
                }
            }
            for x in 0..cols {
                if x + radius < cols {
                    let p = pixel(x + radius);
                    for k in 0..3 {
                        sum[k] += p[k];
                    }
                }
                if x > radius {
                    let p = pixel(x - radius - 1);
                    for k in 0..3 {
                        sum[k] -= p[k];
                    }
                }
                let count = ((x + radius + 1).min(cols) - x.saturating_sub(radius)) as u32;
                rear[base + x * step] = sum.map(|s| ((s + count / 2) / count) as u8);
            }
        }
    }
    let mut tex = RgbImage::new(2 * w as u32, h as u32);
    for (y, row) in tex.as_mut().chunks_exact_mut(6 * w).enumerate() {
        for (dst, src) in row.chunks_exact_mut(3).zip(
            front[y * w..(y + 1) * w]
                .iter()
                .chain(&rear[y * w..(y + 1) * w]),
        ) {
            dst.copy_from_slice(src);
        }
    }
    let mut buf = Cursor::new(Vec::new());
    tex.write_to(&mut buf, ImageFormat::Png)
        .map_err(|_| "Could not encode refined texture")?;
    Ok(buf.into_inner())
}

pub(super) fn project(
    points: &[[f32; 3]],
    faces: &[[u32; 3]],
    min: [f32; 3],
    max: [f32; 3],
    old: &[u8],
    reference: Option<&[u8]>,
) -> Check<Projection> {
    let im = input(old, reference)?;
    let (w, h) = (im.width() as usize, im.height() as usize);
    if min[0] >= max[0] || min[1] >= max[1] {
        return Err("No front-facing area to texture");
    }
    let pixels: Vec<_> = points
        .iter()
        .map(|p| {
            [
                (p[0] - min[0]) / (max[0] - min[0]) * (w - 1) as f32,
                (max[1] - p[1]) / (max[1] - min[1]) * (h - 1) as f32,
                p[2],
            ]
        })
        .collect();
    let depth = raster(&pixels, faces, w, h);
    let tolerance = 2. * ((max[0] - min[0]) / w as f32).max((max[1] - min[1]) / h as f32);
    let rear = faces
        .iter()
        .map(|f| {
            let [a, b, c] = f.map(|i| pixels[i as usize]);
            let [p, q, r] = f.map(|i| points[i as usize].map(f64::from));
            let normal = super::cross(super::sub(q, p), super::sub(r, p));
            if normal[2] <= 0.28 * super::len(normal) {
                return true;
            }
            let center: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.);
            let idx = (center[1].round() as usize).min(h - 1) * w
                + (center[0].round() as usize).min(w - 1);
            let span = a[2].max(b[2]).max(c[2]) - a[2].min(b[2]).min(c[2]);
            depth[idx] > center[2] + tolerance + span * 0.5
        })
        .collect();
    Ok(Projection {
        pixels,
        rear,
        width: w as f32,
        height: h as f32,
        png: atlas(&im, &depth)?,
    })
}
