//! Replace three visible disks with contour rings, a folded return and a
//! recessed lining. Everything remains in one indexed, skinned primitive.
use super::*;
use crate::inspect::Rig;
use serde_json::json;
use std::f64::consts::TAU;

const N: usize = 64;
const HALF: usize = N / 2;
mod articulation;
mod eyes;
pub use eyes::EyeStyle;
const NAMES: [&str; 15] = [
    "blinkLeft",
    "blinkRight",
    "browRaise",
    "smile",
    "jawOpen",
    "leftLookLeft",
    "leftLookRight",
    "leftLookUp",
    "leftLookDown",
    "rightLookLeft",
    "rightLookRight",
    "rightLookUp",
    "rightLookDown",
    "lipRound",
    "tongueUp",
];
type Motion = [V; NAMES.len()];
const STILL: Motion = [[0.; 3]; NAMES.len()];
const CUT: &str =
    "A feature crosses an obscured surface or a seam. Check guides and use two subdivision passes.";

// Coordinates in feature widths, positive Y down, following the two corners.
struct Patch {
    index: usize,
    center: XY,
    width: f64,
    slope: f64,
    scale: f64,
    samples: Vec<([XY; 3], Face)>,
    splits: Vec<(u32, u32, u32, f64)>,
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn area(a: XY, b: XY, c: XY) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

impl Patch {
    fn new(f: &Features, index: usize) -> Self {
        let (a, b) = (f.anchors[2 * index], f.anchors[2 * index + 1]);
        let width = b[0] - a[0];
        Self {
            index,
            center: midpoint(a, b),
            width,
            slope: (b[1] - a[1]) / width,
            scale: width * f.spacing,
            samples: vec![],
            splits: vec![],
        }
    }
    fn local(&self, f: &Features, p: [f32; 3]) -> XY {
        let [x, y] = f.local([p[0] as f64, p[1] as f64]);
        let u = (x - self.center[0]) / self.width;
        [u, (y - self.center[1]) / self.width - u * self.slope]
    }
    fn world(&self, f: &Features, [x, y]: XY, z: f64) -> [f32; 3] {
        let u = self.center[0] + self.width * x;
        let v = self.center[1] + self.width * (y + x * self.slope);
        let [a, b] = f.axis;
        [
            (f.origin[0] + f.spacing * (a * u + b * v)) as f32,
            (f.origin[1] + f.spacing * (b * u - a * v)) as f32,
            z as f32,
        ]
    }
    fn down(&self, f: &Features, dx: f64, dy: f64, dz: f64) -> V {
        let [a, b] = f.axis;
        [a * dx + b * dy, b * dx - a * dy, dz].map(|v| v * self.scale)
    }
    fn sample(&self, mesh: &Surface, q: XY) -> Check<(f64, [f32; 2])> {
        for &([a, b, c], face) in &self.samples {
            let d = area(a, b, c);
            let w = [area(q, b, c) / d, area(a, q, c) / d, area(a, b, q) / d];
            if w.iter().all(|&v| v >= -1e-6) {
                let z = dot(w, face.map(|i| mesh.points[i as usize][2] as f64));
                let uv = std::array::from_fn(|k| {
                    dot(w, face.map(|i| mesh.uv[i as usize][k] as f64)) as f32
                });
                return Ok((z, uv));
            }
        }
        Err(CUT)
    }
    // Clip only the visible island. Each crossing edge is split once. The
    // loop must be a single, consistently oriented cycle around the feature.
    fn cut(&mut self, mesh: &mut Surface, f: &Features, inside: &[bool]) -> Check<Vec<(f64, u32)>> {
        let xy: Vec<_> = mesh.points.iter().map(|&p| self.local(f, p)).collect();
        let norm = |[x, y]: XY| [x / 0.69, y / 0.435];
        let dist = |p| {
            let [x, y] = norm(p);
            x * x + y * y - 1.
        };
        let mut cuts = HashMap::new();
        let mut ring = vec![];
        let mut edges = std::collections::HashSet::new();
        for face in std::mem::take(&mut mesh.faces) {
            let tri = face.map(|i| xy[i as usize]);
            let within =
                face.map(|i| inside.get(i as usize) == Some(&true) && dist(xy[i as usize]) < 0.);
            if !within.contains(&true) {
                mesh.faces.push(face);
                continue;
            }
            if !face.iter().all(|&i| inside.get(i as usize) == Some(&true))
                || area(tri[0], tri[1], tri[2]) >= 0.
                || self.samples.len() >= 12000
            {
                return Err(CUT);
            }
            self.samples.push((tri, face));
            if !within.contains(&false) {
                continue;
            }
            let mut poly = vec![];
            let mut pair = vec![];
            for j in 0..3 {
                let (a, b) = (face[j], face[(j + 1) % 3]);
                if !within[j] {
                    poly.push(a);
                }
                if within[j] == within[(j + 1) % 3] {
                    continue;
                }
                let id = *cuts.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (mut lo, mut hi) = if within[j] { (0., 1.) } else { (1., 0.) };
                    let at =
                        |t| std::array::from_fn(|k| mix(xy[a as usize][k], xy[b as usize][k], t));
                    for _ in 0..32 {
                        let t = (lo + hi) * 0.5;
                        if dist(at(t)) < 0. { lo = t } else { hi = t }
                    }
                    let id = mesh.interpolate([a, b, b], [1. - lo, lo, 0.], [0.; 3]);
                    self.splits.push((id, a, b, lo));
                    let [x, y] = norm(at(lo));
                    ring.push(((-y).atan2(x).rem_euclid(TAU), id));
                    id
                });
                poly.push(id);
                pair.push(id);
            }
            edges.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
            for j in 2..poly.len() {
                let tri = [poly[0], poly[j - 1], poly[j]];
                if normal(&mesh.points, tri)[2] <= 0. {
                    return Err(CUT);
                }
                mesh.faces.push(tri);
            }
        }
        ring.sort_by(|a, b| a.0.total_cmp(&b.0));
        if ring.len() < 12 || ring.len() != edges.len() {
            return Err(CUT);
        }
        for j in 0..ring.len() {
            let (a, b) = (ring[j].1, ring[(j + 1) % ring.len()].1);
            if !edges.contains(&(a.min(b), a.max(b))) {
                return Err(CUT);
            }
        }
        Ok(ring)
    }
}

fn vertex(
    mesh: &mut Surface,
    motion: &mut Vec<Motion>,
    p: [f32; 3],
    uv: [f32; 2],
    delta: Motion,
) -> u32 {
    let i = mesh.points.len();
    mesh.points.push(p);
    mesh.uv.push(uv);
    motion.push(delta);
    i as u32
}

// Merge the irregular cut and regular contour in polar order. Start with
// the edge between the last two samples before zero on each loop.
fn stitch(mesh: &mut Surface, outer: &[(f64, u32)], inner: &[u32]) -> Check<()> {
    let (mut a, mut b) = (outer.last().unwrap().1, inner[N - 1]);
    let (mut i, mut j) = (0, 0);
    while i < outer.len() || j < N {
        let tri = if i < outer.len() && (j == N || outer[i].0 <= TAU * j as f64 / N as f64) {
            let next = outer[i].1;
            i += 1;
            let t = [a, next, b];
            a = next;
            t
        } else {
            let next = inner[j];
            j += 1;
            let t = [a, next, b];
            b = next;
            t
        };
        if normal(&mesh.points, tri)[2] <= 0. {
            return Err(CUT);
        }
        mesh.faces.push(tri);
    }
    Ok(())
}

type Face = [u32; 3];
const ROWS: usize = 10;
type Color = [u8; 3];
fn blend(a: Color, b: Color, t: f64) -> Color {
    std::array::from_fn(|k| mix(a[k] as f64, b[k] as f64, t.clamp(0., 1.)) as u8)
}

struct Atlas {
    pixels: RgbImage,
    height: u32,
    style: Option<EyeStyle>,
}

impl Atlas {
    fn new(src: &Analysis, style: Option<EyeStyle>) -> Check<Self> {
        let original = texture::decode(view(&src.doc["bufferViews"][2], src.bin)?)?;
        let (w, h) = original.dimensions();
        if w < 512 || w > 4096 || h > 4096 {
            return Err("Use a Studio atlas between 512 and 4096 pixels wide.");
        }
        let mut pixels = RgbImage::new(w, h + 256 + if style.is_some() { eyes::HEIGHT } else { 0 });
        for (x, y, p) in original.enumerate_pixels() {
            pixels.put_pixel(x, y, Rgb([p[0], p[1], p[2]]));
        }
        let mut atlas = Self {
            pixels,
            height: h,
            style,
        };
        if let Some(style) = style {
            style.paint(&mut atlas);
        }
        Ok(atlas)
    }
    fn color(&self, [u, v]: [f32; 2]) -> Color {
        let w = self.pixels.width();
        self.pixels
            .get_pixel(
                ((u * w as f32) as u32).min(w - 1),
                ((v * self.height as f32) as u32).min(self.height - 1),
            )
            .0
    }
    fn original(&self, [u, v]: [f32; 2]) -> [f32; 2] {
        [u, v * self.height as f32 / self.pixels.height() as f32]
    }
    // Separate padded strips for eyelids, lips and returns. Never paint on
    // the existing atlas. The duplicated last column seals the angular seam.
    fn strip(&self, index: usize, i: usize, row: usize) -> [f32; 2] {
        [
            (15. + 6. * i as f32) / self.pixels.width() as f32,
            (self.height as f32 + 15. + 80. * index as f32 + 6. * row as f32) / self.height as f32,
        ]
    }
    fn bake(&mut self, index: usize, colors: &[[Color; N]; ROWS]) {
        let small = RgbImage::from_fn(N as u32 + 5, ROWS as u32 + 4, |x, y| {
            Rgb(colors[(y as usize).saturating_sub(2).min(ROWS - 1)][(x as usize + N - 2) % N])
        });
        let mut strip = image::imageops::resize(
            &small,
            small.width() * 6,
            small.height() * 6,
            image::imageops::FilterType::Triangle,
        );
        if let Some(style) = self.style.filter(|_| index < 2) {
            style.line_lids(index, &mut strip);
        }
        image::imageops::replace(
            &mut self.pixels,
            &strip,
            0,
            (self.height + 80 * index as u32) as i64,
        );
    }
}

impl Patch {
    fn build(
        &self,
        mesh: &mut Surface,
        f: &Features,
        atlas: &mut Atlas,
        motion: &mut Vec<Motion>,
        outer: &[(f64, u32)],
    ) -> Check<usize> {
        let eye = self.index != 2;
        let style = atlas.style.filter(|_| eye);
        let mut colors = [[[0; 3]; N]; ROWS];
        let mut border = vec![];
        let mut rows = [[0; N + 1]; ROWS];
        let mut panel = [[0; HALF + 1]; 9];

        for i in 0..N {
            let (s, t) = (TAU * i as f64 / N as f64).sin_cos();
            let sign = if i <= HALF { -1. } else { 1. };
            let arc = s * s;
            let x = 0.5 * t;
            let mid = if eye { 0.046 * arc } else { 0. };
            let open = if eye { 0.192 * arc } else { 0. };
            let edge = mid + sign * open;
            let outside = [0.605 * t, -0.36 * s];
            let (oz, uv) = self.sample(mesh, outside)?;
            let base = self.sample(mesh, [x, mid])?.0;
            let rim = base + self.scale * arc * if eye { 0.035 } else { 0.041 };
            let recess = if style.is_some() {
                0.112
            } else if eye {
                0.145
            } else {
                0.165
            };
            let back = rim - self.scale * recess;
            let outer_color = atlas.color(uv);
            let skin = atlas.color(self.sample(mesh, [x * 0.68, 0.32])?.1);
            let ink = if eye {
                blend(skin, [23, 13, 20], if sign < 0. { 0.9 } else { 0.45 })
            } else {
                [62, 23, 32]
            };

            for r in 0..ROWS {
                let u = (r as f64 / 7.).min(1.);
                let fold = (r as f64 - 7.).max(0.) / 2.;
                let mut q = [mix(outside[0], x, u), mix(outside[1], edge, u)];
                q[1] += sign * arc * fold * if eye { 0.018 } else { 0.17 };
                let bow = if !eye && sign < 0. {
                    0.026 * bell((t.abs() - 0.3) / 0.22)
                } else {
                    0.
                };
                let profile = if eye {
                    [0., 0., -0.006, -0.012, 0., 0.014, 0.014, 0., 0., 0.]
                } else {
                    [
                        0.,
                        0.,
                        0.,
                        0.022,
                        0.047 + bow,
                        0.051 + bow,
                        0.031,
                        0.,
                        0.,
                        0.,
                    ]
                };
                // A small overbite keeps the closed returns distinct in 3D.
                let mut z = mix(mix(oz, rim, u), back, fold)
                    + self.scale
                        * arc
                        * (profile[r]
                            - if sign > 0. {
                                0.008 * u * (1. - fold)
                            } else {
                                0.
                            });
                if let Some(style) = style {
                    if sign < 0. && (4..=6).contains(&r) {
                        let outer = if self.index == 0 { -t } else { t };
                        z += self.scale
                            * style.lashes
                            * arc
                            * (0.7 + 0.4 * outer)
                            * [0.009, 0.034, 0.022][r - 4];
                    }
                }
                let p = self.world(f, q, z);
                let mut delta = STILL;
                if eye {
                    // Most travel comes from the upper lid. Neither the
                    // stationary panel nor its painted iris follows a blink.
                    let travel = (0.036 * arc - sign * open) * u * (1. - fold);
                    delta[self.index] = if r == 7 {
                        // Both margins must reach the same 3D seam. Keeping the
                        // neutral depth offset exposes the panel at oblique yaw.
                        let seam =
                            self.world(f, [x, mid + 0.036 * arc], rim + self.scale * 0.01 * arc);
                        sub(seam.map(f64::from), p.map(f64::from))
                    } else {
                        self.down(f, 0., travel, 0.01 * arc * u * (1. - fold))
                    };
                } else {
                    let travel = if sign > 0. { 0.15 } else { -0.024 };
                    delta[4] = self.down(
                        f,
                        0.,
                        travel * arc * u * (1. - fold),
                        -0.014 * arc * u * (1. - fold),
                    );
                }
                let color = if eye {
                    match r {
                        0..=5 => blend(outer_color, skin, smooth(u * 1.6)),
                        6 => blend(skin, ink, if sign < 0. { 0.64 } else { 0.15 }),
                        _ => ink,
                    }
                } else {
                    match r {
                        0..=5 => atlas.color(self.sample(mesh, q)?.1),
                        6 => blend(skin, [130, 54, 59], 0.62),
                        7 => ink,
                        _ => [47, 15, 26],
                    }
                };
                colors[r][i] = color;
                if r == 0 {
                    border.push(vertex(mesh, motion, p, uv, delta));
                }
                rows[r][i] = vertex(mesh, motion, p, atlas.strip(self.index, i, r), delta);
                if i == 0 {
                    rows[r][N] = vertex(mesh, motion, p, atlas.strip(self.index, N, r), delta);
                }
            }
            if i <= HALF {
                for j in 0..=8 {
                    if (i == 0 || i == HALF) && j > 0 {
                        panel[j][i] = panel[0][i];
                        continue;
                    }
                    let v = j as f64 / 4. - 1.;
                    let q = [x, mid + arc * v * if eye { 0.21 } else { 0.17 }];

                    let p = if j == 0 || j == 8 || i == 0 || i == HALF {
                        let id = rows[ROWS - 1][if j == 8 { (N - i) % N } else { i }] as usize;
                        // The lower contour is created later. Its boundary
                        // positions are copied after the full loop is built.
                        mesh.points[id]
                    } else {
                        let bulge = if eye { 0.042 } else { -0.07 };
                        self.world(f, q, back + self.scale * bulge * arc * (1. - v * v))
                    };
                    let uv = if style.is_some() {
                        atlas.eye_uv(self.index, q)
                    } else if eye {
                        self.sample(mesh, q)?.1
                    } else {
                        atlas.strip(self.index, HALF / 2, ROWS - 1)
                    };

                    let mut delta = STILL;
                    if eye && i > 0 && i < HALF && j > 0 && j < 8 {
                        self.gaze(f, x, v, style.is_some(), &mut delta);
                    }
                    panel[j][i] = vertex(mesh, motion, p, uv, delta);
                }
            }
        }
        for i in 1..HALF {
            let id = panel[8][i] as usize;
            let edge = rows[ROWS - 1][N - i] as usize;
            mesh.points[id] = mesh.points[edge];
            motion[id] = motion[edge];
        }
        atlas.bake(self.index, &colors);
        stitch(mesh, outer, &border)?;
        // Reverse the diagonal at the return so a closed rim does not
        // intersect the opposite wall near a shared corner.
        for (layer, pair) in rows.windows(2).enumerate() {
            for i in 0..N {
                let [a, b, c, d] = [pair[0][i], pair[0][i + 1], pair[1][i + 1], pair[1][i]];
                if (i % HALF < HALF / 2) != (layer >= 7) {
                    mesh.faces.extend([[a, b, d], [b, c, d]]);
                } else {
                    mesh.faces.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
        let panel_start = mesh.faces.len();
        for j in 0..8 {
            for i in 0..HALF {
                let [a, b, c, d] = [
                    panel[j][i],
                    panel[j][i + 1],
                    panel[j + 1][i + 1],
                    panel[j + 1][i],
                ];
                if b != c {
                    mesh.faces.push([a, b, c]);
                }
                if a != d {
                    mesh.faces.push([a, c, d]);
                }
            }
        }
        Ok(panel_start)
    }
}

// Strip discarded disk vertices before binding. Keep UV duplicates, sharing
// the normal and displacement at their identical geometric positions.
fn compact(mesh: &mut Surface, motion: Vec<Motion>) -> Vec<Motion> {
    let mut map = vec![u32::MAX; mesh.points.len()];
    for &i in mesh.faces.iter().flatten() {
        map[i as usize] = 0;
    }
    let mut kept = vec![];
    for (i, id) in map.iter_mut().enumerate() {
        if *id == 0 {
            *id = kept.len() as u32;
            mesh.points[kept.len()] = mesh.points[i];
            mesh.uv[kept.len()] = mesh.uv[i];
            kept.push(motion[i]);
        }
    }
    for i in mesh.faces.iter_mut().flatten() {
        *i = map[*i as usize];
    }
    mesh.points.truncate(kept.len());
    mesh.uv.truncate(kept.len());
    kept
}

fn neutral(src: &Analysis, mesh: &Surface, atlas: &Atlas) -> Check<Vec<u8>> {
    let qa = &src.topology;
    let qb = crate::topology::analyze(&mesh.points, &mesh.faces);
    if qa.boundary != qb.boundary
        || qa.non_manifold != qb.non_manifold
        || qa.winding != qb.winding
        || qa.degenerate != qb.degenerate
        || qa.components + articulation::PARTS != qb.components
    {
        return Err("The new contours did not close cleanly. Check the guides.");
    }
    let mut ns = vec![[0.; 3]; mesh.points.len()];
    for &tri in &mesh.faces {
        let n = normal(&mesh.points, tri);
        for i in tri {
            let sum = &mut ns[qb.canonical[i as usize] as usize];
            for k in 0..3 {
                sum[k] += n[k];
            }
        }
    }
    let mut data = vec![];
    for (i, p) in mesh.points.iter().enumerate() {
        let n = ns[qb.canonical[i] as usize];
        let l = len(n);
        if l == 0. {
            return Err("Invalid normal at an expression contour.");
        }
        let uv = atlas.original(mesh.uv[i]);
        data.extend(
            p.iter()
                .copied()
                .chain(n.map(|x| (x / l) as f32))
                .chain(uv)
                .flat_map(f32::to_le_bytes),
        );
    }
    let indices = mesh
        .faces
        .iter()
        .flatten()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    let (lo, hi) = bounds(&mesh.points);
    let mut doc = src.doc.clone();
    doc["images"][0]["mimeType"] = json!("image/png");
    cleanup::pack(
        doc,
        data,
        indices,
        Some(&texture::encode(&atlas.pixels)?),
        lo,
        hi,
    )
}

fn sparse(doc: &mut serde_json::Value, bin: &mut Vec<u8>, values: &[[f32; 3]]) -> Check<usize> {
    let mut indices = vec![];
    let mut bytes = vec![];
    for (i, v) in values.iter().enumerate() {
        if *v == [0.; 3] {
            continue;
        }
        if v.iter().any(|x| !x.is_finite()) {
            return Err("Invalid expression delta.");
        }
        indices.extend((i as u32).to_le_bytes());
        bytes.extend(v.iter().flat_map(|x| x.to_le_bytes()));
    }
    let count = indices.len() / 4;
    if count == 0 {
        return Err("No visible movement for one of the facial controls.");
    }
    let mut push = |data: Vec<u8>| {
        let views = doc["bufferViews"].as_array_mut().unwrap();
        let view = views.len();
        views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":data.len()}));
        bin.extend(data);
        view
    };
    let ids = push(indices);
    let data = push(bytes);
    let (lo, hi) = bounds(values);
    let accessors = doc["accessors"].as_array_mut().unwrap();
    let id = accessors.len();
    accessors.push(json!({"type":"VEC3","componentType":5126,"count":values.len(),"min":lo,"max":hi,
        "sparse":{"count":count,"indices":{"bufferView":ids,"componentType":5125},"values":{"bufferView":data}}}));
    Ok(id)
}

fn export(
    bytes: &[u8],
    motion: &[Motion],
    f: &Features,
    pivot: V,
    panels: &[[usize; 2]],
    style: Option<EyeStyle>,
    speech: &[crate::face::Cue],
) -> Check<Vec<u8>> {
    // Sample weights in the closed pose so both sides of each lid seam
    // follow the same bones when the head turns. Keep the GLB at rest.
    let rig = Rig::fit(bytes)?.bind_with_samples(bytes, |i, p| {
        std::array::from_fn(|k| p[k] + motion[i][0][k] as f32 + motion[i][1][k] as f32)
    })?;
    let src = read(&rig)?;
    let mut doc = src.doc.clone();
    let mut bin = src.bin.to_vec();
    let rest = normals(&src, &src.points);
    let mut targets = vec![];
    for k in 0..NAMES.len() {
        let deltas: Vec<_> = motion.iter().map(|m| m[k].map(|x| x as f32)).collect();
        let moved: Vec<_> = src
            .points
            .iter()
            .zip(&deltas)
            .map(|(p, d)| std::array::from_fn(|j| p[j] + d[j]))
            .collect();
        for &tri in &src.faces {
            if tri.iter().all(|&i| deltas[i as usize] == [0.; 3]) {
                continue;
            }
            let a = normal(&src.points, tri);
            let b = normal(&moved, tri);
            if len(b) < 0.01 * len(a) || dot(a, b) < -0.3 * len(a) * len(b) {
                return Err("A facial expression would fold the mesh. Check the guides.");
            }
        }
        let ns = normals(&src, &moved);
        let dn: Vec<_> = src
            .topology
            .canonical
            .iter()
            .map(|&v| {
                let i = v as usize;
                sub(ns[i], rest[i]).map(|x| x as f32)
            })
            .collect();
        let pos = sparse(&mut doc, &mut bin, &deltas)?;
        let n = sparse(&mut doc, &mut bin, &dn)?;
        targets.push(json!({"POSITION":pos,"NORMAL":n}));
    }
    let mesh = &mut doc["meshes"][0];
    mesh["primitives"][0]["targets"] = json!(targets);
    mesh["weights"] = json!([0.; NAMES.len()].to_vec());
    mesh["extras"]["targetNames"] = json!(NAMES);
    mesh["extras"]["faceCenter"] = json!([pivot[0], pivot[1] - 0.35 * f.spacing, pivot[2]]);
    mesh["extras"]["eyeSpacing"] = json!(f.spacing);
    mesh["extras"]["facePanelTriangles"] = json!(panels);
    if let Some(style) = style {
        mesh["extras"]["eyeStyle"] = json!(style);
    }
    articulation::animate(&mut doc, &mut bin, speech)?;
    cleanup::encode(doc, bin)
}

impl Guides {
    pub fn expression_rig(&self, bytes: &[u8], image: &[u8], r: Relief) -> Check<Vec<u8>> {
        self.speaking_rig(bytes, image, r, &crate::face::example_speech())
    }

    pub fn speaking_rig(
        &self,
        bytes: &[u8],
        image: &[u8],
        r: Relief,
        speech: &[crate::face::Cue],
    ) -> Check<Vec<u8>> {
        crate::face::validate_speech(speech)?;
        if let Some(style) = r.eye_style {
            style.validate()?;
        }
        let Prepared {
            result,
            inside,
            features: f,
            pivot,
            ..
        } = self.prepare(bytes, image, r)?;
        let src = read(&result)?;
        let mut mesh = Surface::load(&src)?;
        let mut atlas = Atlas::new(&src, r.eye_style)?;
        if let Some(style) = r.eye_style {
            style.sculpt_brows(&f, &mut mesh, &inside)?;
        }
        let mut patches = Vec::new();
        for index in 0..3 {
            let mut patch = Patch::new(&f, index);
            let ring = patch.cut(&mut mesh, &f, &inside)?;
            patches.push((patch, ring));
        }
        let mut motion = vec![STILL; mesh.points.len()];
        let mut panels = Vec::new();
        for (patch, ring) in &patches {
            let start = patch.build(&mut mesh, &f, &mut atlas, &mut motion, ring)?;
            panels.push([start, mesh.faces.len()]);
        }
        let mouth = &patches[2].0;
        let oral_start = mesh.points.len();
        mouth.oral_parts(&f, &mut mesh, &mut motion, &mut atlas)?;
        for (i, &p) in mesh.points.iter().enumerate() {
            if !inside.get(i).copied().unwrap_or(true) {
                continue;
            }
            let [x, y] = f.local([p[0] as f64, p[1] as f64]);
            let brow = bell((x.abs() - 0.5) / 0.28)
                * smooth((-y - 0.12) / 0.085)
                * smooth((y + 0.38) / 0.145);
            motion[i][2] =
                [f.axis[1] * -0.045, f.axis[0] * 0.045, 0.006].map(|v| v * f.spacing * brow);
            let [u, v] = mouth.local(&f, p);
            let t = (2. * u).clamp(-1., 1.);
            let lift = smooth((0.69 - u.abs()) / 0.21) * smooth((0.39 - v.abs()) / 0.25);
            motion[i][3] = mouth.down(
                &f,
                0.051 * t * lift,
                -0.078 * t * t * lift,
                0.012 * t * t * lift,
            );
            let round = smooth((0.69 - u.abs()) / 0.32) * smooth((0.39 - v.abs()) / 0.27);
            motion[i][13] = mouth.down(&f, -0.135 * u * round, 0., 0.047 * round);
            if i >= oral_start {
                continue;
            }
            let chin = smooth((v - 0.18) / 0.25)
                * smooth((f.anchors[6][1] - y) / 0.18)
                * smooth((1.22 - u.abs()) / 0.58);
            let follow = mouth.down(&f, 0., 0.049 * chin, -0.025 * chin);
            for j in 0..3 {
                motion[i][4][j] += follow[j];
            }
        }
        // A clipped triangle can be very narrow. Keep every new boundary
        // point on its parent edge under all linear combinations of poses.
        for (patch, _) in &patches {
            for &(id, a, b, t) in &patch.splits {
                motion[id as usize] = std::array::from_fn(|k| {
                    std::array::from_fn(|j| {
                        mix(motion[a as usize][k][j], motion[b as usize][k][j], t)
                    })
                });
            }
        }
        let motion = compact(&mut mesh, motion);
        let bytes = neutral(&src, &mesh, &atlas)?;
        export(&bytes, &motion, &f, pivot, &panels, r.eye_style, speech)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Features, Surface) {
        let f = Features {
            origin: [0., 0.],
            axis: [1., 0.],
            spacing: 1.,
            anchors: [
                [-0.75, 0.],
                [-0.25, 0.],
                [0.25, 0.],
                [0.75, 0.],
                [-0.25, 0.8],
                [0.25, 0.8],
                [0., 1.2],
            ],
        };
        let mut grid = Surface {
            points: vec![],
            uv: vec![],
            faces: vec![],
        };
        for y in 0..=40 {
            for x in 0..=40 {
                grid.points
                    .push([-1. + x as f32 / 40., -0.5 + y as f32 / 40., 0.]);
                grid.uv.push([x as f32 / 40., y as f32 / 40.]);
                if x > 0 && y > 0 {
                    let i = y * 41 + x;
                    grid.faces.extend([[i - 42, i - 41, i], [i - 42, i, i - 1]]);
                }
            }
        }
        (f, grid)
    }

    #[test]
    fn eyelid_patch_preserves_outer_edges_and_keeps_iris_still() {
        let (f, mut grid) = fixture();
        let mut patch = Patch::new(&f, 0);
        let inside = vec![true; grid.points.len()];
        let ring = patch.cut(&mut grid, &f, &inside).unwrap();
        let mut motion = vec![STILL; grid.points.len()];
        let mut atlas = Atlas {
            pixels: RgbImage::new(512, 768),
            height: 512,
            style: None,
        };
        let start = patch
            .build(&mut grid, &f, &mut atlas, &mut motion, &ring)
            .unwrap();
        let motion = compact(&mut grid, motion);
        let qa = crate::topology::analyze(&grid.points, &grid.faces);
        assert_eq!(
            (qa.boundary, qa.winding, qa.non_manifold, qa.degenerate),
            (160, 0, 0, 0)
        );
        assert!(motion.iter().any(|m| len(m[0]) > 0.05));
        assert!(motion.iter().all(|m| m[1] == [0.; 3]));
        for &v in grid.faces[start..].iter().flatten() {
            assert_eq!(motion[v as usize][0], [0.; 3]);
        }
    }

    #[test]
    fn illustrated_brows_and_lashes_are_local_and_adjustable() {
        let (f, mut grid) = fixture();
        let mut mask = vec![true; grid.points.len()];
        let center = 30 * 41 + 20;
        mask[center] = false;
        let original = grid.points.clone();
        let off = EyeStyle {
            brows: 0.,
            lashes: 0.,
            ..Default::default()
        };
        off.sculpt_brows(&f, &mut grid, &mask).unwrap();
        assert_eq!(grid.points, original);
        let on = EyeStyle {
            brows: 1.,
            lashes: 1.,
            ..off
        };
        on.sculpt_brows(&f, &mut grid, &mask).unwrap();
        assert_eq!(grid.points[center], original[center]);
        assert!(grid.points[center - 1][2] > 0.01);
        assert_eq!(grid.points[20 * 41 + 20], original[20 * 41 + 20]);
        let mut strip = RgbImage::from_pixel(414, 84, Rgb([255; 3]));
        off.line_lids(0, &mut strip);
        assert!(strip.pixels().all(|c| c.0 == [255; 3]));
        on.line_lids(0, &mut strip);
        // The upper lash flares at the outer corner, the lower rim stays light.
        assert!(strip.get_pixel(15 + 24 * 6, 48)[0] < 50);
        assert!(strip.get_pixel(15 + 8 * 6, 48)[0] > 240);
        assert!(strip.get_pixel(15 + 40 * 6, 48)[0] > 240);
    }

    #[test]
    fn occluded_patch_and_empty_morph_are_rejected() {
        let (f, mut grid) = fixture();
        let inside = vec![false; grid.points.len()];
        assert!(Patch::new(&f, 0).cut(&mut grid, &f, &inside).is_err());
        let mut doc = json!({"bufferViews":[],"accessors":[]});
        let mut bin = vec![];
        assert!(sparse(&mut doc, &mut bin, &[[0.; 3]]).is_err());
        assert!(sparse(&mut doc, &mut bin, &[[f32::NAN; 3]]).is_err());
        assert!(bin.is_empty());
    }
}
