use super::Check;
use super::ViewAngle;
use image::{ImageFormat, ImageReader, RgbImage, RgbaImage, imageops};
use std::{
    collections::{HashMap, VecDeque},
    io::Cursor,
};

pub(super) struct Projection {
    pub atlas: RgbImage,
    pub pixels: Vec<[f32; 3]>,
    pub rear: Vec<bool>,
    pub width: f32,
    pub height: f32,
}

pub(super) fn decode(bytes: &[u8]) -> Check<RgbaImage> {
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

fn interior_colors(
    input: &RgbaImage,
    depth: &[f32],
    check_overlap: bool,
) -> Check<(Vec<Color>, Vec<bool>)> {
    let (w, h) = (input.width() as usize, input.height() as usize);
    let mut front: Vec<Color> = input.pixels().map(|p| [p[0], p[1], p[2]]).collect();
    let mut mask = vec![false; w * h];
    let mut valid = vec![false; w * h];
    let mut union = 0;
    for (i, p) in input.pixels().enumerate() {
        mask[i] = p[3] >= 200 && depth[i].is_finite();
        union += usize::from(p[3] >= 200 || depth[i].is_finite());
    }
    if check_overlap && (union == 0 || mask.iter().filter(|&&v| v).count() * 2 < union) {
        return Err(
            "The additional image barely matches the model silhouette. Check the angle, pose and background.",
        );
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
    Ok((front, mask))
}

fn atlas(input: &RgbaImage, depth: &[f32]) -> Check<RgbImage> {
    let (w, h) = (input.width() as usize, input.height() as usize);
    let (front, mask) = interior_colors(input, depth, false)?;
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
    Ok(tex)
}

pub(super) fn encode(tex: &RgbImage) -> Check<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    tex.write_to(&mut buf, ImageFormat::Png)
        .map_err(|_| "Could not encode refined texture")?;
    Ok(buf.into_inner())
}

pub(super) fn existing(bytes: &[u8]) -> Check<RgbImage> {
    let image = decode(bytes)?;
    if !matches!(image.width(), 1024 | 2048) || !matches!(image.height(), 512 | 1024) {
        return Err("Load the original front image to rebuild this atlas.");
    }
    Ok(image::DynamicImage::ImageRgba8(image).into_rgb8())
}

pub(super) struct ExtraChart {
    // Horizontal coordinates stay in pixels until the final atlas width is known.
    pub uv: Vec<[f32; 2]>,
    pub scores: Vec<f32>,
    pub offset: u32,
    depth: Vec<f32>,
    tolerance: f32,
    pub fit: Fit,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Fit {
    pub shift: [i32; 2],
    pub scale: [i32; 2],
    pub overlap: f32,
}

impl Fit {
    // Subpixel resampling is avoided to preserve small markings. Fit parameters
    // are measured in pixels, about the center of the cropped reference.
    fn coord(self, i: usize, length: usize, axis: usize) -> i32 {
        i as i32
            + self.shift[axis]
            + ((i as f32 / (length - 1) as f32 - 0.5) * self.scale[axis] as f32).round() as i32
    }
}

// Coarse-to-fine silhouette registration. Penalize resizing and keep the
// initial bounds fit unless the overlap improves by a meaningful amount.
fn align(source: RgbaImage, depth: &[f32]) -> (RgbaImage, Fit) {
    let (w, h) = (source.width() as usize, source.height() as usize);
    let foreground: Vec<_> = source.pixels().map(|p| p[3] >= 200).collect();
    let score = |fit: Fit, stride: usize| {
        let mut intersection = 0usize;
        let mut union = 0usize;
        let xs: Vec<_> = (0..w).map(|x| fit.coord(x, w, 0) as usize).collect();
        for y in 0..h {
            let sy = fit.coord(y, h, 1) as usize;
            // Offset successive rows so that thin features between grid lines
            // still influence the fit in both dimensions.
            for x in ((y * 13 % stride)..w).step_by(stride) {
                let sx = xs[x];
                let a = depth[y * w + x].is_finite();
                let b = sx < w && sy < h && foreground[sy * w + sx];
                intersection += usize::from(a && b);
                union += usize::from(a || b);
            }
        }
        intersection as f32 / union.max(1) as f32
    };
    let mut initial = Fit::default();
    initial.overlap = score(initial, 1);
    if initial.overlap >= 0.985 {
        return (source, initial);
    }
    let mut best = initial;
    for step in [16, 8, 4, 2, 1] {
        let stride = if step >= 8 { 32 } else { 16 };
        let objective = |trial: Fit| {
            score(trial, stride) - 0.0002 * (trial.scale[0].abs() + trial.scale[1].abs()) as f32
        };
        let mut highest = objective(best);
        for axis in [0, 1] {
            let center = best;
            let limit = [w, h][axis] as i32 / 16;
            for shift in [0, -step, step] {
                for scale in [0, -2 * step, 2 * step] {
                    let mut trial = center;
                    trial.shift[axis] += shift;
                    trial.scale[axis] += scale;
                    if trial.shift[axis].abs() > limit || trial.scale[axis].abs() > limit * 2 {
                        continue;
                    }
                    let overlap = objective(trial);
                    if overlap > highest + 0.0005 {
                        best = trial;
                        highest = overlap;
                    }
                }
            }
        }
    }
    best.overlap = score(best, 1);
    if best.overlap < initial.overlap + 0.005 {
        return (source, initial);
    }
    let aligned = RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let u = best.coord(x as usize, w, 0) as u32;
        let v = best.coord(y as usize, h, 1) as u32;
        source
            .get_pixel_checked(u, v)
            .copied()
            .unwrap_or(image::Rgba([0; 4]))
    });
    (aligned, best)
}

type EdgeUv = [[f32; 2]; 2];
type EdgeSample = (EdgeUv, usize);

#[derive(Default)]
pub(super) struct Seams {
    edges: HashMap<[u32; 2], EdgeSample>,
    pairs: Vec<(EdgeSample, EdgeSample)>,
}

impl Seams {
    pub fn record(&mut self, ids: [u32; 3], uv: [[f32; 2]; 3], chart: usize) {
        for i in 0..3 {
            let j = (i + 1) % 3;
            let (a, b) = if ids[i] < ids[j] { (i, j) } else { (j, i) };
            let key = [ids[a], ids[b]];
            let edge = ([uv[a], uv[b]], chart);
            if let Some(other) = self.edges.remove(&key) {
                if other.1 != chart {
                    self.pairs.push((other, edge));
                }
            } else {
                self.edges.insert(key, edge);
            }
        }
    }

    // Base UVs keep their original color. Two secondary views meet halfway.
    // Stop feathering at depth jumps so a sleeve cannot tint the torso behind it.
    pub fn feather(self, atlas: &mut RgbImage, charts: &[ExtraChart]) {
        let (w, h) = atlas.dimensions();
        let sample = |[a, b]: EdgeUv, t: f32| {
            let x = ((a[0] + (b[0] - a[0]) * t) * w as f32) as u32;
            let y = ((a[1] + (b[1] - a[1]) * t) * h as f32) as u32;
            (x.min(w - 1), y.min(h - 1))
        };
        let mut queue = VecDeque::new();
        let mut seen = vec![false; (w * h) as usize];
        for (first, second) in self.pairs {
            for ((edge, id), (other, neighbor)) in [(first, second), (second, first)] {
                if id == 0 {
                    continue;
                }
                let chart = &charts[id - 1];
                let cw = chart.depth.len() / h as usize;
                let (a, b) = sample(edge, 0.);
                let (c, d) = sample(edge, 1.);
                let steps = a.abs_diff(c).max(b.abs_diff(d)).max(1);
                for step in 0..=steps {
                    let t = step as f32 / steps as f32;
                    let (x, y) = sample(edge, t);
                    if !chart.contains(x, y, cw)
                        || std::mem::replace(&mut seen[(y * w + x) as usize], true)
                    {
                        continue;
                    }
                    let (u, v) = sample(other, t);
                    let target = atlas.get_pixel(u, v).0;
                    let color = if neighbor == 0 {
                        target
                    } else {
                        mix(atlas.get_pixel(x, y).0, target, 0.5)
                    };
                    queue.push_back((x, y, id, color, 0));
                }
            }
        }
        let radius = h / 48;
        while let Some((x, y, id, color, distance)) = queue.pop_front() {
            let chart = &charts[id - 1];
            let cw = chart.depth.len() / h as usize;
            let p = atlas.get_pixel_mut(x, y);
            let t = distance as f32 / radius as f32;
            p.0 = mix(p.0, color, 0.96 * (1. - t) * (1. - t));
            if distance + 1 >= radius {
                continue;
            }
            let z = chart.depth[y as usize * cw + (x - chart.offset) as usize];
            for (nx, ny) in [(x - 1, y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if ny >= h || !chart.contains(nx, ny, cw) || seen[(ny * w + nx) as usize] {
                    continue;
                }
                let nz = chart.depth[ny as usize * cw + (nx - chart.offset) as usize];
                if (z - nz).abs() > chart.tolerance * 2. {
                    continue;
                }
                seen[(ny * w + nx) as usize] = true;
                queue.push_back((nx, ny, id, color, distance + 1));
            }
        }
    }
}

impl ExtraChart {
    fn contains(&self, x: u32, y: u32, width: usize) -> bool {
        x >= self.offset
            && x - self.offset < width as u32
            && self.depth[y as usize * width + (x - self.offset) as usize].is_finite()
    }
}

// Transform the second camera to +Z. Screen right reverses when looking
// from behind. The two profiles describe camera position, not handedness.
fn orient([x, y, z]: [f32; 3], angle: ViewAngle) -> [f32; 3] {
    match angle {
        ViewAngle::Rear => [-x, y, -z],
        ViewAngle::PositiveX => [-z, y, x],
        ViewAngle::NegativeX => [z, y, -x],
    }
}

pub(super) fn add_view(
    base: &mut RgbImage,
    points: &[[f32; 3]],
    faces: &[[u32; 3]],
    angle: ViewAngle,
    bytes: &[u8],
) -> Check<ExtraChart> {
    let rotated: Vec<_> = points.iter().map(|&p| orient(p, angle)).collect();
    let (min, max) = super::bounds(&rotated);
    let (dx, dy) = (max[0] - min[0], max[1] - min[1]);
    if dx <= 0. || dy <= 0. {
        return Err("No projected area from this angle.");
    }
    let source = input(&[], Some(bytes))?;
    let (w, h) = (source.width() as usize, base.height() as usize);
    let source = if source.height() == base.height() {
        source
    } else {
        imageops::resize(
            &source,
            w as u32,
            h as u32,
            imageops::FilterType::CatmullRom,
        )
    };
    let pixels: Vec<_> = rotated
        .iter()
        .map(|p| {
            [
                (p[0] - min[0]) / dx * (w - 1) as f32,
                (max[1] - p[1]) / dy * (h - 1) as f32,
                p[2],
            ]
        })
        .collect();
    let depth = raster(&pixels, faces, w, h);
    let (source, fit) = align(source, &depth);
    let (colors, mask) = interior_colors(&source, &depth, true)?;
    // Compare the actual viewing cosines. A profile should not win over a
    // better front or back view just because its input came last.
    let tolerance = 2. * (dx / w as f32).max(dy / h as f32);
    let scores = faces
        .iter()
        .map(|&f| {
            let n = super::normal(&rotated, f);
            let len = super::len(n);
            if n[2] <= (0.28 * len).max(super::normal(points, f)[2]) {
                return 0.;
            }
            let tri = f.map(|i| pixels[i as usize]);
            let center: [f32; 3] =
                std::array::from_fn(|k| (tri[0][k] + tri[1][k] + tri[2][k]) / 3.);
            // Test near corners and along each edge as well as the centroid.
            // Reject triangles straddling depth discontinuities or alpha gaps.
            for i in 0..3 {
                let a = tri[i];
                let b = tri[(i + 1) % 3];
                let mid = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
                for p in [a, mid, center] {
                    let [x, y, z]: [f32; 3] =
                        std::array::from_fn(|k| center[k] * 0.22 + p[k] * 0.78);
                    let idx = (y.round() as usize).min(h - 1) * w + (x.round() as usize).min(w - 1);
                    if !mask[idx] || (depth[idx] - z).abs() > tolerance {
                        return 0.;
                    }
                }
            }
            (n[2] / len) as f32
        })
        .collect();
    // Repeat both edges into a gutter to isolate the charts under filtering.
    let left = base.width();
    let offset = left + 8;
    let width = offset + w as u32 + 4;
    let mut atlas = RgbImage::new(width, h as u32);
    imageops::replace(&mut atlas, base, 0, 0);
    for y in 0..h as u32 {
        for x in left..left + 4 {
            atlas.put_pixel(x, y, *base.get_pixel(left - 1, y));
        }
        for x in left + 4..width {
            let i = y as usize * w + (x.saturating_sub(offset) as usize).min(w - 1);
            atlas.put_pixel(x, y, image::Rgb(colors[i]));
        }
    }
    *base = atlas;
    let uv = pixels
        .iter()
        .map(|[x, y, _]| [offset as f32 + x + 0.5, (y + 0.5) / h as f32])
        .collect();
    Ok(ExtraChart {
        uv,
        scores,
        offset,
        depth,
        tolerance,
        fit,
    })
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
        atlas: atlas(&im, &depth)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seams_match_between_cameras_but_stop_at_arm_depth_changes() {
        let mut atlas = RgbImage::from_fn(32, 512, |x, _| {
            if x < 16 {
                image::Rgb([200, 40, 60])
            } else {
                image::Rgb([20, 80, 140])
            }
        });
        let chart = |offset| ExtraChart {
            uv: vec![],
            scores: vec![],
            offset,
            fit: Fit::default(),
            tolerance: 0.01,
            depth: (0..8 * 512)
                .map(|i| if i % 8 < 4 { 1. } else { 0. })
                .collect(),
        };
        let mut seams = Seams::default();
        let uv = |x: f32| [[x / 32., 0.25], [x / 32., 0.75]];
        seams.pairs.push(((uv(10.5), 1), (uv(26.5), 2)));
        seams.feather(&mut atlas, &[chart(8), chart(24)]);
        assert!(atlas.get_pixel(10, 240)[0].abs_diff(atlas.get_pixel(26, 240)[0]) < 10);
        assert_ne!(atlas.get_pixel(11, 240).0, [200, 40, 60]);
        assert_eq!(atlas.get_pixel(12, 240).0, [200, 40, 60]);
        assert_eq!(atlas.get_pixel(28, 240).0, [20, 80, 140]);
        assert_eq!(atlas.get_pixel(1, 240).0, [200, 40, 60]);
    }

    #[test]
    fn shifted_silhouette_is_registered_without_moving_a_good_fit() {
        let im = RgbaImage::from_fn(256, 256, |x, y| {
            image::Rgba([
                7,
                11,
                14,
                if (60..190).contains(&x) && (25..220).contains(&y) {
                    255
                } else {
                    0
                },
            ])
        });
        let depth: Vec<_> = (0..256 * 256)
            .map(|i| {
                if (52..182).contains(&(i % 256)) && (29..224).contains(&(i / 256)) {
                    1.
                } else {
                    f32::NEG_INFINITY
                }
            })
            .collect();
        let (fitted, fit) = align(im, &depth);
        assert!(fit.overlap > 0.98, "{fit:?}");
        let (_, again) = align(fitted, &depth);
        assert_eq!(again.shift, [0, 0]);
    }

    #[test]
    fn rear_depth_occludes_the_inner_layer() {
        let mut points = Vec::new();
        for z in [-1., 0.] {
            for (x, y) in [(0., 0.), (0., 1.), (1., 1.), (1., 0.)] {
                points.push([x, y, z]);
            }
        }
        let faces = [[0, 1, 2], [2, 3, 0], [4, 5, 6], [6, 7, 4]];
        let source = RgbaImage::from_fn(20, 20, |x, y| {
            let a = if (1..19).contains(&x) && (1..19).contains(&y) {
                255
            } else {
                0
            };
            image::Rgba([150, 20, 0, a])
        });
        let mut bytes = Cursor::new(Vec::new());
        source.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let mut atlas = RgbImage::new(1024, 512);
        let chart = add_view(
            &mut atlas,
            &points,
            &faces,
            ViewAngle::Rear,
            bytes.get_ref(),
        )
        .unwrap();
        assert_eq!(chart.scores, [1., 1., 0., 0.]);
    }

    #[test]
    fn reject_insufficient_silhouette_overlap() {
        let image = RgbaImage::from_pixel(8, 8, image::Rgba([120, 20, 40, 255]));
        let mut depth = vec![f32::NEG_INFINITY; 64];
        depth[..24].fill(1.);
        assert!(interior_colors(&image, &depth, true).is_err());
        assert!(interior_colors(&image, &depth, false).is_ok());
    }
}
