//! Fixed orthographic views, visible-surface picking and bounded local edits.
//! All edits start from the same immutable snapshot, including MCP previews.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{Rgb, RgbImage};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

mod construct;
pub mod face;
#[cfg(test)]
mod face_study;
pub(crate) use construct::construct;
mod reference;
mod sculpt;
pub use reference::SharedReference;
const SIZE: usize = 384;
const CAMERAS: [Camera; 4] = [
    Camera::Front,
    Camera::PositiveX,
    Camera::Rear,
    Camera::NegativeX,
];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Camera {
    Front,
    PositiveX,
    Rear,
    NegativeX,
}

impl Camera {
    fn project(self, [x, y, z]: V) -> V {
        match self {
            Self::Front => [x, -y, z],
            Self::Rear => [-x, -y, -z],
            Self::PositiveX => [-z, -y, x],
            Self::NegativeX => [z, -y, -x],
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Brush {
    pub camera: Camera,
    pub x: usize,
    pub y: usize,
    pub radius: f64,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Inspect,
    Smooth,
    Hair,
    Define,
    Inflate,
    Fit,
    FitSheet,
    GuidedHair,
    Sculpt,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub images: Vec<String>,
    pub detail: Option<String>,
    pub original_detail: Option<String>,
    pub changes: Option<String>,
    pub flips: usize,
    pub passes: usize,
    pub selected: usize,
    pub moved: usize,
    pub fragments: usize,
    pub detached_triangles: usize,
    pub max_shift_percent: f64,
    pub fit_error: Option<[f64; 2]>,
    pub normal_angle: Option<[f64; 2]>,
    #[serde(skip)]
    pub candidate: Option<Vec<u8>>,
}

struct Frame {
    center: V,
    span: f64,
}
impl Frame {
    fn new(points: &[[f32; 3]]) -> Check<Self> {
        let (lo, hi) = bounds(points);
        let (lo, hi) = (lo.map(f64::from), hi.map(f64::from));
        let span = sub(hi, lo).into_iter().fold(0., f64::max);
        if span <= 0. {
            return Err("No visible surface.");
        }
        Ok(Self {
            span,
            center: std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5),
        })
    }
    fn pixel(&self, p: [f32; 3], camera: Camera) -> V {
        camera
            .project(sub(p.map(f64::from), self.center))
            .map(|v| (0.5 + 0.91 * v / self.span) * SIZE as f64)
    }
}

// Rasterize both sides. The depth winner is also the triangle picked by a click.
#[derive(Clone, Copy)]
struct Hit {
    face: usize,
    depth: f64,
    bary: V,
}
// A 2x crop rendered at 4x the sampling density supports native 4x inspection.
fn raster(
    src: &Analysis,
    points: &[[f32; 3]],
    frame: &Frame,
    camera: Camera,
    crop: Option<Brush>,
) -> Check<Vec<Hit>> {
    let side = if crop.is_some() { SIZE * 2 } else { SIZE };
    let projected: Vec<_> = points
        .iter()
        .map(|&p| {
            let mut pixel = frame.pixel(p, camera);
            if let Some(b) = crop {
                for (i, center) in [b.x, b.y].into_iter().enumerate() {
                    pixel[i] = (pixel[i] - center as f64 - 0.5) * 4. + SIZE as f64;
                }
            }
            pixel
        })
        .collect();
    let mut hits = vec![
        Hit {
            face: usize::MAX,
            depth: f64::NEG_INFINITY,
            bary: [0.; 3]
        };
        side * side
    ];
    let mut budget = 50_000_000usize;
    for (face, ids) in src.faces.iter().enumerate() {
        let [a, b, c] = ids.map(|i| projected[i as usize]);
        let u = sub(b, a);
        let v = sub(c, a);
        let det = u[0] * v[1] - u[1] * v[0];
        if det.abs() < 1e-12 {
            continue;
        }
        let range = |k: usize| {
            (a[k].min(b[k]).min(c[k]) as usize)
                ..(a[k].max(b[k]).max(c[k]).ceil() as usize).min(side)
        };
        let (xs, ys) = (range(0), range(1));
        budget = budget
            .checked_sub(xs.len() * ys.len())
            .ok_or("Too many overlapping triangles to render.")?;
        for y in ys {
            for x in xs.clone() {
                let (dx, dy) = (x as f64 + 0.5 - a[0], y as f64 + 0.5 - a[1]);
                let s = (dx * v[1] - dy * v[0]) / det;
                let t = (dy * u[0] - dx * u[1]) / det;
                if s.min(t) < -1e-8 || s + t > 1.00000001 {
                    continue;
                }
                let depth = a[2] + s * u[2] + t * v[2];
                let hit = &mut hits[y * side + x];
                if depth > hit.depth {
                    *hit = Hit {
                        face,
                        depth,
                        bary: [1. - s - t, s, t],
                    };
                }
            }
        }
    }
    Ok(hits)
}

// Reuse the depth buffer for dimensioned parts. Flat normals preserve sharp corners.
pub(crate) fn assembly_views(bytes: &[u8], colors: &[[u8; 3]]) -> Check<Vec<String>> {
    use boolmesh::{Mat3, Vec3};
    let src = read(bytes)?;
    let front = Mat3::IDENTITY;
    let side = Mat3::from_rotation_y(-std::f64::consts::FRAC_PI_2);
    let top = Mat3::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let iso = Mat3::from_rotation_x(0.48) * Mat3::from_rotation_y(-0.63);
    [iso, front, side, top]
        .into_iter()
        .map(|rotation| {
            let points: Vec<_> = src
                .points
                .iter()
                .map(|p| {
                    (rotation * Vec3::from_array(p.map(f64::from)))
                        .as_vec3()
                        .to_array()
                })
                .collect();
            let frame = Frame::new(&points)?;
            let shades: Vec<_> = src
                .faces
                .iter()
                .zip(colors)
                .map(|(&f, c)| {
                    let n = Vec3::from_array(normal(&points, f))
                        .normalize_or_zero()
                        .to_array();
                    let brightness = 0.39 + 0.61 * dot(n, [-0.38, 0.65, 0.65]).clamp(0., 1.);
                    Rgb(c.map(|v| (v as f64 * brightness) as u8))
                })
                .collect();
            let mut image = RgbImage::from_pixel(SIZE as u32, SIZE as u32, Rgb([24, 29, 39]));
            for (pixel, h) in
                image
                    .pixels_mut()
                    .zip(raster(&src, &points, &frame, Camera::Front, None)?)
            {
                if h.face != usize::MAX {
                    *pixel = shades[h.face];
                }
            }
            Ok(STANDARD.encode(texture::encode(&image)?))
        })
        .collect()
}

fn render(src: &Analysis, points: &[[f32; 3]], frame: &Frame, mask: &[f64]) -> Check<Vec<String>> {
    let ns = normals(src, points);
    let ids = &src.topology.canonical;
    CAMERAS
        .iter()
        .map(|&camera| {
            let mut image = RgbImage::from_pixel(SIZE as u32, SIZE as u32, Rgb([24, 29, 39]));
            for (pixel, h) in image
                .pixels_mut()
                .zip(raster(src, points, frame, camera, None)?)
            {
                if h.face == usize::MAX {
                    continue;
                }
                let face = src.faces[h.face].map(|i| ids[i as usize] as usize);
                let blend = |values: [f64; 3]| dot(h.bary, values);
                let n = camera.project(std::array::from_fn(|k| blend(face.map(|i| ns[i][k]))));
                let intensity = 0.33 + 0.67 * dot(n, [-0.38, -0.56, 0.74]).clamp(0., 1.);
                let color = if blend(face.map(|i| mask[i])) > 0. {
                    [61., 237., 206.]
                } else if src.topology.labels[h.face] != src.topology.largest {
                    [255., 126., 89.]
                } else {
                    [219., 227., 242.]
                };
                *pixel = Rgb(color.map(|v| (v * intensity) as u8));
            }
            Ok(STANDARD.encode(texture::encode(&image)?))
        })
        .collect()
}

fn closeup(
    src: &Analysis,
    points: &[[f32; 3]],
    frame: &Frame,
    brush: Brush,
    weights: &[f64],
    heat: bool,
) -> Check<(String, String)> {
    let camera = brush.camera;
    let side = (2 * SIZE) as u32;
    let mut base = RgbImage::from_pixel(side, side, Rgb([24, 29, 39]));
    let mut layer = base.clone();
    let ns = normals(src, points);
    let hits = raster(src, points, frame, camera, Some(brush))?;
    for ((a, b), h) in base.pixels_mut().zip(layer.pixels_mut()).zip(hits) {
        if h.face == usize::MAX {
            continue;
        }
        let face = src.faces[h.face].map(|j| src.topology.canonical[j as usize] as usize);
        let n = camera.project(std::array::from_fn(|k| dot(h.bary, face.map(|j| ns[j][k]))));
        let light = 0.33 + 0.67 * dot(n, [-0.38, -0.56, 0.74]).clamp(0., 1.);
        let color = if src.topology.labels[h.face] != src.topology.largest {
            [255., 126., 89.]
        } else {
            [219., 227., 242.]
        };
        *a = Rgb(color.map(|c| (c * light) as u8));
        let w = dot(h.bary, face.map(|j| weights[j])).clamp(0., 1.);
        *b = if w == 0. {
            *a
        } else if heat {
            // Linear displacement scale from cool cyan through yellow to red.
            let start = [33., 193., 240.];
            let mid = [255., 218., 60.];
            let end = [255., 65., 50.];
            let (lo, hi, t) = if w < 0.5 {
                (start, mid, 2. * w)
            } else {
                (mid, end, 2. * w - 1.)
            };
            Rgb(std::array::from_fn(|k| {
                ((lo[k] + t * (hi[k] - lo[k])) * (0.7 + 0.3 * light)) as u8
            }))
        } else {
            Rgb([61., 237., 206.].map(|c| (c * light) as u8))
        };
    }
    Ok((
        STANDARD.encode(texture::encode(&base)?),
        STANDARD.encode(texture::encode(&layer)?),
    ))
}

fn neighbors(src: &Analysis) -> Vec<Vec<usize>> {
    let mut graph = vec![vec![]; src.points.len()];
    for f in &src.faces {
        let ids = f.map(|i| src.topology.canonical[i as usize] as usize);
        for i in ids {
            for j in ids {
                if i != j {
                    graph[i].push(j);
                }
            }
        }
    }
    for r in &mut graph {
        r.sort_unstable();
        r.dedup();
    }
    graph
}

// Positive finite floats have the same order as their bit pattern.
fn select(src: &Analysis, frame: &Frame, brush: Brush, graph: &[Vec<usize>]) -> Check<Vec<f64>> {
    if brush.x >= SIZE || brush.y >= SIZE || !(1.0..=40.).contains(&brush.radius) {
        return Err("Choose a pixel in the view and a radius between 1 and 40 percent.");
    }
    let h = raster(src, &src.points, frame, brush.camera, None)?[brush.y * SIZE + brush.x];
    let face = src
        .faces
        .get(h.face)
        .ok_or("Click the model to select a surface.")?;
    let corner = (0..3)
        .max_by(|&a, &b| h.bary[a].total_cmp(&h.bary[b]))
        .unwrap();
    let seed = src.topology.canonical[face[corner] as usize] as usize;
    let limit = frame.span * brush.radius / 100.;
    let mut distance = vec![f64::INFINITY; graph.len()];
    distance[seed] = 0.;
    let mut queue = BinaryHeap::from([Reverse((0u64, seed))]);
    while let Some(Reverse((bits, i))) = queue.pop() {
        if f64::from_bits(bits) > distance[i] {
            continue;
        }
        for &j in &graph[i] {
            let d = distance[i]
                + len(sub(
                    src.points[i].map(f64::from),
                    src.points[j].map(f64::from),
                ));
            if d < limit && d < distance[j] {
                distance[j] = d;
                queue.push(Reverse((d.to_bits(), j)));
            }
        }
    }
    Ok(distance
        .iter()
        .map(|&d| {
            let t = (1. - d / limit).max(0.);
            t * t * (3. - 2. * t)
        })
        .collect())
}

// Compare outer profiles in common height bands. Preserve aspect ratio, align
// the foreground centers and keep the coordinate frame fixed for both scores.
const BANDS: usize = 96;
type Profile = [[f64; 2]; BANDS];
struct Target {
    camera: Camera,
    goal: Profile,
    source: Profile,
}
fn band(y: f64) -> usize {
    ((y * BANDS as f64) as usize).min(BANDS - 1)
}
fn include(row: &mut [f64; 2], x: f64) {
    row[0] = row[0].min(x);
    row[1] = row[1].max(x);
}
fn profile(points: &[[f32; 3]], frame: &Frame, camera: Camera, height: f64) -> Profile {
    let mut rows = [[f64::INFINITY, f64::NEG_INFINITY]; BANDS];
    for p in points {
        let [x, y, _] = camera.project(sub(p.map(f64::from), frame.center));
        include(&mut rows[band(0.5 + y / height)], x);
    }
    rows
}
fn foreground(bytes: &[u8]) -> Check<image::RgbaImage> {
    let mut im = texture::decode(bytes)?;
    if im.width() < 16
        || im.height() < 16
        || u64::from(im.width()) * u64::from(im.height()) > 16_777_216
    {
        return Err("Use a reference at least 16 pixels on each side, up to 16 megapixels.");
    }
    if im.pixels().all(|p| p[3] == 255) {
        crate::matte::remove_uniform_background(&mut im);
    }
    Ok(im)
}

// Use gaps in foreground occupancy, rather than equal thirds which can cut hands.
fn split_sheet(im: &image::RgbaImage) -> Check<Vec<(u32, u32)>> {
    let mut columns = vec![false; im.width() as usize];
    for (x, _, p) in im.enumerate_pixels() {
        if p[3] > 100 {
            columns[x as usize] = true;
        }
    }
    let mut spans: Vec<(u32, u32)> = Vec::new();
    let gap = (im.width() / 100).max(2);
    for (x, filled) in columns.into_iter().enumerate() {
        if !filled {
            continue;
        }
        let x = x as u32;
        match spans.last_mut() {
            Some((_, r)) if x <= *r + gap => *r = x + 1,
            _ => spans.push((x, x + 1)),
        }
    }
    if spans.len() != 3 || spans.iter().any(|&(l, r)| r - l < im.width() / 15) {
        return Err(
            "Use a single row of three separate figures on a plain background, with gaps between views.",
        );
    }
    Ok(spans)
}
fn target(
    im: &image::RgbaImage,
    camera: Camera,
    src: &Analysis,
    frame: &Frame,
    height: f64,
) -> Check<Target> {
    let (mut l, mut r, mut t, mut b) = (im.width(), 0, im.height(), 0);
    let mut count = 0usize;
    for (x, y, p) in im.enumerate_pixels() {
        if p[3] > 100 {
            l = l.min(x);
            r = r.max(x);
            t = t.min(y);
            b = b.max(y);
            count += 1;
        }
    }
    if l + 4 >= r || t + 16 >= b || count * 100 > im.width() as usize * im.height() as usize * 95 {
        return Err(
            "Cannot isolate a silhouette. Use a matching pose on a transparent or plain background.",
        );
    }
    let mut goal = [[f64::INFINITY, f64::NEG_INFINITY]; BANDS];
    for (x, y, p) in im.enumerate_pixels() {
        if p[3] > 100 {
            let row = band((y - t) as f64 / (b - t) as f64);
            include(
                &mut goal[row],
                (x as f64 - (l + r) as f64 * 0.5) * height / (b - t) as f64,
            );
        }
    }
    let source = profile(&src.points, frame, camera, height);
    let target = Target {
        camera,
        goal,
        source,
    };
    if target.error(&source, height)? > 0.12 {
        return Err("Silhouettes differ too much. Check camera, pose and background.");
    }
    Ok(target)
}
impl Target {
    fn error(&self, actual: &Profile, height: f64) -> Check<f64> {
        let mut n = 0;
        let mut total = 0.;
        for (row, goal) in actual.iter().zip(self.goal) {
            if row[0].is_finite() && goal[0].is_finite() {
                total += (row[0] - goal[0]).abs() + (row[1] - goal[1]).abs();
                n += 2;
            }
        }
        if n < BANDS {
            return Err("Too few matching height bands to fit this mesh.");
        }
        Ok(total / (height * n as f64))
    }
    fn correction(&self, p: V, height: f64) -> V {
        let [x, y, _] = self.camera.project(p);
        let row = band(0.5 + y / height);
        let mut delta = 0.;
        let mut weight = 0.;
        for j in row.saturating_sub(2)..=(row + 2).min(BANDS - 1) {
            let [l, r] = self.source[j];
            if l >= r || !self.goal[j][0].is_finite() {
                continue;
            }
            let k = usize::from(x > (l + r) * 0.5);
            let edge = self.source[j][k];
            let falloff = (1. - (edge - x).abs() / ((r - l) * 0.3)).clamp(0., 1.);
            let w = (3 - row.abs_diff(j)) as f64;
            delta += w * (self.goal[j][k] - edge).clamp(-height * 0.02, height * 0.02) * falloff;
            weight += w;
        }
        let dx = delta / weight.max(1.);
        match self.camera {
            Camera::Front => [dx, 0., 0.],
            Camera::Rear => [-dx, 0., 0.],
            Camera::PositiveX => [0., 0., -dx],
            Camera::NegativeX => [0., 0., dx],
        }
    }
}

fn pack_edit(src: &Analysis, points: &[[f32; 3]]) -> Check<Vec<u8>> {
    let views = &src.doc["bufferViews"];
    let mut vertices = view(&views[0], src.bin)?.to_vec();
    let stride = vertices.len() / points.len();
    let indices = src
        .faces
        .iter()
        .flatten()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    let texture = if stride == 32 {
        Some(view(&views[2], src.bin)?)
    } else {
        None
    };
    let ns = normals(src, points);
    for (i, v) in vertices.chunks_exact_mut(stride).enumerate() {
        if points[i] == src.points[i] {
            continue;
        }
        let n = ns[src.topology.canonical[i] as usize];
        for k in 0..3 {
            v[4 * k..4 * k + 4].copy_from_slice(&points[i][k].to_le_bytes());
            if stride == 32 && len(n) > 0. {
                v[12 + 4 * k..16 + 4 * k].copy_from_slice(&(n[k] as f32).to_le_bytes());
            }
        }
    }
    let (lo, hi) = bounds(points);
    validate(
        src,
        cleanup::pack(src.doc.clone(), vertices, indices, texture, lo, hi)?,
    )
}

pub fn review(
    bytes: &[u8],
    brush: Option<Brush>,
    op: Operation,
    strength: f64,
    references: &[(Camera, &[u8])],
) -> Check<Review> {
    let mut src = read(bytes)?;
    if !(0.01..=1.0).contains(&strength)
        || src.points.len() > 1_000_000
        || src.faces.len() > 2_000_000
    {
        return Err(
            "Use 1–100% strength and a model under one million vertices and two million triangles.",
        );
    }
    if !cleanup::supported(&src.doc, src.bin, src.points.len(), src.faces.len() * 3) {
        return Err("Region tools require a Studio or Skeuos mesh.");
    }
    let frame = Frame::new(&src.points)?;
    let graph = neighbors(&src);
    let mask = match brush {
        Some(b) => select(&src, &frame, b, &graph)?,
        None if op == Operation::Inspect => vec![0.; graph.len()],
        None => return Err("Select a surface first."),
    };
    let mut result = Review {
        images: Vec::new(),
        detail: None,
        original_detail: None,
        changes: None,
        flips: 0,
        passes: 0,
        selected: mask.iter().filter(|&&v| v > 0.).count(),
        moved: 0,
        fragments: src.topology.components - 1,
        detached_triangles: src.topology.removed,
        max_shift_percent: 0.,
        fit_error: None,
        normal_angle: None,
        candidate: None,
    };
    if let Some(b) = brush {
        let (image, overlay) = closeup(&src, &src.points, &frame, b, &mask, false)?;
        result.original_detail = Some(image);
        if op == Operation::Inspect {
            result.detail = Some(overlay);
        }
    }
    if op == Operation::Inspect {
        result.images = render(&src, &src.points, &frame, &mask)?;
        return Ok(result);
    }
    if src.report.quality.as_ref().unwrap().texture_issue.is_some() {
        return Err("Fix invalid texture references before editing.");
    }
    let (lo, hi) = bounds(&src.points);
    let height = hi[1] as f64 - lo[1] as f64;
    let mut targets = vec![];
    if matches!(op, Operation::FitSheet | Operation::GuidedHair) {
        let [(Camera::Front, bytes)] = references else {
            return Err("Supply one turnaround sheet in the front slot.");
        };
        if height <= 0. {
            return Err("The model needs a vertical extent.");
        }
        let sheet = foreground(bytes)?;
        for ((left, right), camera) in split_sheet(&sheet)?.into_iter().zip(CAMERAS) {
            let view =
                image::imageops::crop_imm(&sheet, left, 0, right - left, sheet.height()).to_image();
            targets.push(target(&view, camera, &src, &frame, height)?);
        }
    } else if op == Operation::Fit {
        if height <= 0. || references.len() < 2 || references.len() > 4 {
            return Err("Fit needs at least two matching views including a side.");
        }
        for (i, &(camera, data)) in references.iter().enumerate() {
            if references[..i]
                .iter()
                .any(|&(c, d)| c == camera || d == data)
            {
                return Err("Choose distinct views and images.");
            }
            targets.push(target(&foreground(data)?, camera, &src, &frame, height)?);
        }
        if !targets
            .iter()
            .any(|v| matches!(v.camera, Camera::Front | Camera::Rear))
            || !targets
                .iter()
                .any(|v| matches!(v.camera, Camera::PositiveX | Camera::NegativeX))
        {
            return Err("Combine a front or rear image with a side profile.");
        }
    }
    let mut pinned = vec![false; graph.len()];
    for &(edge, _) in &src.topology.defects {
        for id in edge {
            pinned[id as usize] = true;
        }
    }
    let ns = normals(&src, &src.points);
    let original: Vec<V> = src.points.iter().map(|p| p.map(f64::from)).collect();
    let points = if matches!(
        op,
        Operation::Hair | Operation::GuidedHair | Operation::Smooth | Operation::Sculpt
    ) {
        let (updated, passes) =
            sculpt::fair(&src, &graph, &mask, &pinned, op, strength, &targets, &frame)?;
        result.passes = passes;
        if matches!(op, Operation::Hair | Operation::GuidedHair) {
            result.flips = sculpt::retessellate(&mut src, &updated, &graph, &mask, &pinned)?;
        }
        updated
    } else {
        result.passes = 1;
        let mut changes = vec![[0.; 3]; graph.len()];
        for (i, ring) in graph.iter().enumerate() {
            if mask[i] == 0. || pinned[i] || ring.len() < 3 || len(ns[i]) < 0.5 {
                continue;
            }
            let p = original[i];
            let shortest = ring
                .iter()
                .map(|&j| len(sub(original[j], p)))
                .fold(f64::INFINITY, f64::min);
            let mut offset = 0.;
            let mut sum = 0.;
            for &j in ring {
                let agreement = dot(ns[i], ns[j]);
                let weight = agreement.max(0.).powi(4);
                offset += weight * dot(sub(original[j], p), ns[i]);
                sum += weight;
            }
            let laplace = offset / sum.max(1e-12);
            let delta = match op {
                Operation::Fit | Operation::FitSheet => {
                    let mut d = [0.; 3];
                    let mut counts = [0.; 3];
                    for t in &targets {
                        let k = if matches!(t.camera, Camera::Front | Camera::Rear) {
                            0
                        } else {
                            2
                        };
                        d[k] += t.correction(sub(p, frame.center), height)[k];
                        counts[k] += 1.;
                    }
                    [d[0] / counts[0], 0., d[2] / counts[2]]
                }
                Operation::Inflate => ns[i].map(|n| n * shortest * 0.24),
                Operation::Define => ns[i].map(|n| -n * laplace * 0.65),
                _ => unreachable!(),
            };
            let scale = mask[i] * strength * (shortest * 0.30 / len(delta).max(1e-30)).min(1.);
            changes[i] = delta.map(|v| v * scale);
        }
        // Reduce the entire step if a thin triangle would be damaged.
        let mut points = src.points.clone();
        for attempt in 0..6 {
            for (i, &id) in src.topology.canonical.iter().enumerate() {
                let d = changes[id as usize];
                if d != [0.; 3] {
                    points[i] = std::array::from_fn(|k| {
                        (original[i][k] + d[k] * 0.5f64.powi(attempt)) as f32
                    });
                }
            }
            if src.faces.iter().all(|&f| {
                let old = normal(&src.points, f);
                let new = normal(&points, f);
                len(old) == 0. || dot(old, new) > 0.25 * dot(old, old)
            }) {
                break;
            }
            if attempt == 5 {
                return Err("This edit would collapse a triangle. Choose a smaller region.");
            }
        }
        points
    };
    for (i, p) in points.iter().enumerate() {
        if src.topology.canonical[i] as usize == i && *p != src.points[i] {
            result.moved += 1;
            result.max_shift_percent = result
                .max_shift_percent
                .max(len(sub(p.map(f64::from), original[i])) / frame.span * 100.);
        }
    }
    if result.moved == 0 {
        return Err("No eligible change here. Try a wider selection or a different tool.");
    }
    if !targets.is_empty() {
        let mut errors = [0., 0.];
        for t in &targets {
            let before = t.error(&t.source, height)?;
            let after = t.error(&profile(&points, &frame, t.camera, height), height)?;
            if after > before + 1e-8 {
                return Err("A reference outline got worse. Try another region.");
            }
            errors[0] += before;
            errors[1] += after;
        }
        if errors[1] >= errors[0] {
            return Err("No measured outline improvement. Select an outer contour.");
        }
        result.fit_error = Some(errors.map(|e| e * 100. / targets.len() as f64));
    }
    // Compare the same edges, weighted by surface distance. This describes
    // local variation and does not rank anatomical or artistic quality.
    let after_normals = normals(&src, &points);
    let mut angles = [0.; 2];
    let mut total = 0.;
    for (i, ring) in graph.iter().enumerate() {
        if mask[i] == 0. {
            continue;
        }
        for &j in ring {
            if j <= i || mask[j] == 0. {
                continue;
            }
            let w = mask[i] * mask[j];
            for (angle, field) in angles.iter_mut().zip([&ns, &after_normals]) {
                *angle += w * dot(field[i], field[j]).clamp(-1., 1.).acos().to_degrees();
            }
            total += w;
        }
    }
    if total > 0. {
        result.normal_angle = Some(angles.map(|a| a / total));
    }
    if matches!(
        op,
        Operation::Hair | Operation::GuidedHair | Operation::Smooth
    ) && result.normal_angle.is_some_and(|[a, b]| b > a + 1e-6)
    {
        return Err(
            "This pass increased local surface variation. Try a wider brush or lower strength.",
        );
    }
    let displacement: Vec<_> = points
        .iter()
        .zip(&original)
        .map(|(p, &q)| {
            len(sub(p.map(f64::from), q)) * 100. / (frame.span * result.max_shift_percent)
        })
        .collect();
    let (image, heat) = closeup(&src, &points, &frame, brush.unwrap(), &displacement, true)?;
    result.detail = Some(image);
    result.changes = Some(heat);
    result.candidate = Some(pack_edit(&src, &points)?);
    result.images = render(&src, &points, &frame, &vec![0.; graph.len()])?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let sections: Vec<_> = (0..=100)
            .map(|i| serde_json::json!({"height":i,"inner_radius":10,"outer_radius":20}))
            .collect();
        let part: crate::Part =
            serde_json::from_value(serde_json::json!({"segments":48,"sections_mm":sections}))
                .unwrap();
        part.build().unwrap().glb()
    }
    fn pick() -> Brush {
        Brush {
            camera: Camera::Front,
            x: 192,
            y: 192,
            radius: 12.,
        }
    }
    #[test]
    fn foreground_pick_and_all_edits_preserve_unselected_vertices() {
        let bytes = fixture();
        let src = read(&bytes).unwrap();
        let frame = Frame::new(&src.points).unwrap();
        let weights = select(&src, &frame, pick(), &neighbors(&src)).unwrap();
        for (i, p) in src.points.iter().enumerate() {
            if weights[i] > 0. {
                assert!(p[2] > 0.015); // exported coordinates are meters
            }
        }
        let inspected = review(&bytes, Some(pick()), Operation::Inspect, 1., &[]).unwrap();
        assert!(inspected.candidate.is_none());
        assert_eq!(inspected.images.len(), 4);
        let png = STANDARD.decode(&inspected.images[0]).unwrap();
        assert_eq!(texture::decode(&png).unwrap().dimensions(), (384, 384));
        for op in [
            Operation::Smooth,
            Operation::Define,
            Operation::Hair,
            Operation::Inflate,
            Operation::Sculpt,
        ] {
            let r = review(&bytes, Some(pick()), op, 0.8, &[]).unwrap();
            assert!(r.moved > 0 && r.moved <= inspected.selected);
            let after = read(r.candidate.as_ref().unwrap()).unwrap();
            assert_eq!(after.faces, src.faces);
            for (i, &w) in weights.iter().enumerate() {
                if w == 0. {
                    assert_eq!(src.points[i], after.points[i]);
                }
            }
        }
    }
    #[test]
    fn detailed_views_and_movement_map_match_the_selected_camera() {
        let bytes = fixture();
        let selection = review(&bytes, Some(pick()), Operation::Inspect, 1., &[]).unwrap();
        let edit = review(&bytes, Some(pick()), Operation::Sculpt, 0.8, &[]).unwrap();
        assert_eq!(selection.original_detail, edit.original_detail);
        assert!(selection.changes.is_none());
        assert_ne!(edit.original_detail, edit.detail);
        let decode = |s: &Option<String>| {
            texture::decode(&STANDARD.decode(s.as_ref().unwrap()).unwrap()).unwrap()
        };
        let heat = decode(&edit.changes);
        let clay = decode(&edit.detail);
        assert_eq!(heat.dimensions(), (768, 768));
        assert_ne!(heat.get_pixel(384, 384), clay.get_pixel(384, 384));
        assert_eq!(heat.get_pixel(1, 1), clay.get_pixel(1, 1));
    }

    #[test]
    fn hair_reduces_noise_and_preserves_the_unselected_patch() {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        for y in 0..31u32 {
            for x in 0..31u32 {
                positions.push([
                    x as f32,
                    y as f32,
                    if (x * 7 + y * 19) % 11 < 4 { 0.36 } else { 0. },
                ]);
                let i = y * 31 + x;
                if y < 30 && x < 30 {
                    triangles.extend([[i, i + 1, i + 32], [i, i + 32, i + 31]]);
                }
            }
        }
        let bytes = crate::Mesh {
            positions,
            triangles,
        }
        .glb();
        let src = read(&bytes).unwrap();
        let b = Brush {
            radius: 30.,
            ..pick()
        };
        let result = review(&bytes, Some(b), Operation::Hair, 1., &[]).unwrap();
        let after = read(result.candidate.as_ref().unwrap()).unwrap();
        assert_eq!(result.passes, 20);
        let [before_angle, after_angle] = result.normal_angle.unwrap();
        assert!(after_angle < before_angle * 0.8);
        assert!(result.max_shift_percent <= 1.401);
        let mask = select(&src, &Frame::new(&src.points).unwrap(), b, &neighbors(&src)).unwrap();
        for (i, &w) in mask.iter().enumerate() {
            if w == 0. {
                assert_eq!(src.points[i], after.points[i]);
            }
        }
        for (&old, &new) in src.faces.iter().zip(&after.faces) {
            if old != new {
                assert!(old.into_iter().chain(new).all(|v| mask[v as usize] > 0.));
            }
            assert!(normal(&after.points, new)[2] > 0.);
        }
    }
    #[test]
    fn reject_missing_or_out_of_bounds_selection() {
        let bytes = fixture();
        for b in [
            None,
            Some(Brush { x: 384, ..pick() }),
            Some(Brush { x: 0, ..pick() }),
            Some(Brush {
                radius: 0.,
                ..pick()
            }),
        ] {
            assert!(review(&bytes, b, Operation::Inflate, 0.7, &[]).is_err());
        }
        assert!(review(&bytes, Some(pick()), Operation::Fit, 0.7, &[]).is_err());
        assert!(review(&bytes, Some(pick()), Operation::Smooth, f64::NAN, &[]).is_err());
    }
    #[test]
    fn fit_two_profiles_improves_error_and_refuses_bad_inputs() {
        let bytes = fixture();
        let silhouette = |width| {
            let mut im = RgbImage::from_pixel(128, 256, Rgb([255; 3]));
            for y in 28..=228 {
                for x in 64 - width..=64 + width {
                    im.put_pixel(x, y, Rgb([20; 3]));
                }
            }
            texture::encode(&im).unwrap()
        };
        let mut sheet = RgbImage::from_pixel(384, 256, Rgb([255; 3]));
        for mid in [64u32, 192, 320] {
            for y in 28..=228 {
                for x in mid - 44..=mid + 44 {
                    sheet.put_pixel(x, y, Rgb([20; 3]));
                }
            }
        }
        let png = texture::encode(&sheet).unwrap();
        let fit = review(
            &bytes,
            Some(pick()),
            Operation::FitSheet,
            0.8,
            &[(Camera::Front, &png)],
        )
        .unwrap();
        assert!(fit.moved > 0);
        let a = silhouette(43u32);
        assert!(
            review(
                &bytes,
                Some(pick()),
                Operation::FitSheet,
                0.8,
                &[(Camera::Front, &a)]
            )
            .is_err()
        );
        let b = silhouette(45u32);
        let front = (Camera::Front, a.as_slice());
        let side = (Camera::PositiveX, b.as_slice());
        let preview = review(&bytes, Some(pick()), Operation::Fit, 0.8, &[front, side]).unwrap();
        let [before, after] = preview.fit_error.unwrap();
        assert!(after < before && preview.moved > 0);
        for invalid in [
            [front, front],
            [front, (Camera::PositiveX, &a[..])],
            [front, (Camera::Rear, &b[..])],
            [front, (Camera::PositiveX, &[][..])],
        ] {
            assert!(review(&bytes, Some(pick()), Operation::Fit, 0.8, &invalid).is_err());
        }
    }
}
