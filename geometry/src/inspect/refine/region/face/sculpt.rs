//! A neutral, closed facial surface. All lengths below are fractions of eye spacing.
//! Relief retains the front projection. An optional second pass changes proportions.
use super::super::construct::Surface;
use super::*;
use std::collections::HashMap;
mod expression;
pub use expression::EyeStyle;
mod head;
pub use head::{Head, Profile, ShapeReport};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relief {
    pub eyes: f64,
    pub nose: f64,
    pub lips: f64,
    pub cheeks: f64,
    pub detail: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Head>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eye_style: Option<EyeStyle>,
}
impl Default for Relief {
    fn default() -> Self {
        Self {
            eyes: 0.8,
            nose: 0.55,
            lips: 0.7,
            cheeks: 0.3,
            detail: 2,
            head: None,
            eye_style: None,
        }
    }
}

#[derive(Serialize)]
pub struct Sculpt {
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub moved: usize,
    pub added: usize,
    pub triangles: usize,
    pub max_depth_percent: f64,
    pub before: Vec<Views>,
    pub after: Vec<Views>,
    pub shape: Option<ShapeReport>,
}

fn midpoint(a: XY, b: XY) -> XY {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}
fn distance(a: XY, b: XY) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn bell(t: f64) -> f64 {
    (-t * t).exp()
}

// Horizontal is set by the character's eyes, vertical points toward the chin.
struct Features {
    origin: XY,
    axis: XY,
    spacing: f64,
    anchors: [XY; 7],
}

impl Features {
    fn local(&self, p: XY) -> XY {
        let [a, b] = self.axis;
        let (x, y) = (p[0] - self.origin[0], p[1] - self.origin[1]);
        [
            (a * x + b * y) / self.spacing,
            (b * x - a * y) / self.spacing,
        ]
    }

    fn new(fit: &Alignment, guides: &Guides, frame: &Frame, match_front: bool) -> Check<Self> {
        let mut anchors = [[0.; 2]; 7];
        let scale = frame.span / (0.91 * SIZE as f64);
        let [a, b, _, _, _, _] = fit.matrix;
        for (i, hit) in fit.anchors.iter().enumerate() {
            let hit = hit
                .as_ref()
                .ok_or("Place all seven visible or uncertain anchors to sculpt a face.")?;
            let pair = guides.anchors[i].ok_or("Missing face anchor")?;
            // Pull the centerline slightly toward the reference. Check points
            // are deliberately excluded, including the independent nose check.
            let dx = pair.reference[0] - hit.projected[0];
            let dy = pair.reference[1] - hit.projected[1];
            // When fitting proportions the whole surface will move. Start
            // from the original guides to avoid applying the offset twice.
            let k = if match_front {
                0.
            } else {
                0.25 * pair.weight() * scale / (a * a + b * b)
            };
            anchors[i] = [
                hit.position[0] + k * (a * dx + b * dy),
                hit.position[1] - k * (a * dy - b * dx),
            ];
        }
        let left = midpoint(anchors[0], anchors[1]);
        let right = midpoint(anchors[2], anchors[3]);
        let d = distance(left, right);
        if !(45.0..=205.0).contains(&(d / scale))
            || fit
                .anchors
                .iter()
                .flatten()
                .any(|h| h.error > 0.16 * d / scale * a.hypot(b))
        {
            return Err("Use a closer front crop and align the seven points more accurately.");
        }
        let mut face = Self {
            origin: midpoint(left, right),
            axis: [(right[0] - left[0]) / d, (right[1] - left[1]) / d],
            spacing: d,
            anchors,
        };
        face.anchors = anchors.map(|p| face.local(p));
        let p = face.anchors;
        let lips = midpoint(p[4], p[5]);
        if [0, 2, 4].into_iter().any(|i| {
            !(0.24..=0.85).contains(&(p[i + 1][0] - p[i][0]))
                || (p[i + 1][1] - p[i][1]).abs() > 0.23
        }) || !(0.42..=1.3).contains(&lips[1])
            || lips[0].abs() > 0.22
            || p[6][0].abs() > 0.32
            || !(0.15..=0.85).contains(&(p[6][1] - lips[1]))
        {
            return Err(
                "Check the eye corners, lip width and chin. This sculpt requires a near-frontal face.",
            );
        }
        Ok(face)
    }

    fn depth(&self, [x, y]: XY, r: Relief) -> (f64, f64) {
        let p = self.anchors;
        let mut z = 0.;
        let mut envelope = 0.;
        // A recessed socket around a convex eye, with separate upper and
        // lower lid rims that meet at the marked corners. No hole is cut.
        for i in [0, 2] {
            let [cx, cy] = midpoint(p[i], p[i + 1]);
            let width = p[i + 1][0] - p[i][0];
            let t = 2. * (x - cx) / width;
            let v = (y - cy - 0.5 * t * (p[i + 1][1] - p[i][1])) / width;
            let arc = (1. - t * t).max(0.);
            let upper = v + 0.145 * arc;
            let lower = v - 0.235 * arc;
            let lids = smooth(arc * 2.5)
                * (0.065 * bell(upper / 0.076) - 0.038 * bell((upper + 0.127) / 0.076)
                    + 0.039 * bell(lower / 0.074));
            let socket = -0.106 * bell(t / 1.16) * bell(v / 0.49);
            let globe = 0.108 * bell(t / 0.8) * bell((v - 0.055) / 0.206);
            let brow = 0.040 * bell(t / 1.12) * bell((v + 0.49) / 0.21);
            z += r.eyes * width * (lids + socket + globe + brow);
            envelope += r.eyes * bell(t / 1.5) * bell(v / 0.68)
                + r.cheeks * bell((x - cx) / 0.38) * bell((y - 0.38) / 0.31);
            z += r.cheeks * 0.031 * bell((x - cx) / 0.29) * bell((y - 0.38) / 0.23);
        }
        let [mx, my] = midpoint(p[4], p[5]);
        let nx = x - mx * (y / my).clamp(0., 1.);
        let ny = y - 0.60 * my;
        let bridge = 0.041 * bell(nx / 0.104) * bell((y - 0.26 * my) / 0.27);
        let tip = 0.074 * bell(nx / 0.107) * bell(ny / 0.103);
        let wings = 0.028 * bell((nx.abs() - 0.103) / 0.054) * bell((ny - 0.023) / 0.066);
        let base = -0.020 * bell(nx / 0.132) * bell((ny - 0.09) / 0.046)
            - 0.023 * bell((nx.abs() - 0.073) / 0.035) * bell((ny - 0.061) / 0.026);
        z += r.nose * (bridge + tip + wings + base);
        envelope += r.nose * bell(nx / 0.21) * bell((ny + 0.11) / 0.33);
        // Taper the paired lips to a closed seam at each corner.
        let width = p[5][0] - p[4][0];
        let t = 2. * (x - mx) / width;
        let v = (y - my - 0.5 * t * (p[5][1] - p[4][1])) / width;
        let bow = 0.046 * bell((t.abs() - 0.29) / 0.19);
        let lips = 0.064 * bell((v + 0.094 + bow) / 0.084) + 0.078 * bell((v - 0.122) / 0.105)
            - 0.041 * bell(v / 0.057)
            - 0.022 * bell((v - 0.292) / 0.095);
        z += r.lips * width * smooth((1. - t * t) * 1.45) * lips;
        envelope += r.lips * bell(t / 1.33) * bell(v / 0.39);
        z += r.cheeks * 0.016 * bell((x - p[6][0]) / 0.23) * bell((y - p[6][1] + 0.16) / 0.12);
        let mask = smooth((0.91 - x.abs()) / 0.22)
            * smooth((y + 0.34) / 0.13)
            * smooth((p[6][1] - 0.055 - y) / 0.12);
        (z * mask, smooth(envelope * 1.65) * mask)
    }
}

// Estimate a continuous base surface from the original tangent planes.
// Updating only Z preserves the projected location of the original UVs.
struct Base {
    cells: HashMap<(i32, i32), Vec<(V, V)>>,
    radius: f64,
}

impl Base {
    fn new(src: &Analysis, inside: &[bool], spacing: f64) -> Check<Self> {
        let mut base = Self {
            cells: HashMap::new(),
            radius: spacing * 0.115,
        };
        let ns = normals(src, &src.points);
        for (i, &p) in src.points.iter().enumerate() {
            if inside[i] && src.topology.canonical[i] as usize == i && ns[i][2] > 0.25 {
                let p = p.map(f64::from);
                let cell = base.cell(p);
                let samples = base.cells.entry(cell).or_default();
                if samples.len() >= 256 {
                    return Err("Too many overlapping face samples.");
                }
                samples.push((p, ns[i]));
            }
        }
        Ok(base)
    }
    fn cell(&self, p: V) -> (i32, i32) {
        (
            (p[0] / self.radius).floor() as i32,
            (p[1] / self.radius).floor() as i32,
        )
    }
    fn correction(&self, p: V) -> f64 {
        let (x, y) = self.cell(p);
        let (mut sum, mut total) = (0., 0.);
        for i in -2..=2 {
            for j in -2..=2 {
                if let Some(samples) = self.cells.get(&(x.saturating_add(i), y.saturating_add(j))) {
                    for &(q, n) in samples {
                        let d = sub(p, q);
                        let r2 = dot(d, d) / self.radius.powi(2);
                        if r2 >= 4. {
                            continue;
                        }
                        let w = ((-r2).exp() - (-4f64).exp()).powi(2);
                        let plane = -(d[0] * n[0] + d[1] * n[1]) / n[2];
                        sum += w * (0.65 * plane - d[2]);
                        total += w;
                    }
                }
            }
        }
        (sum / total.max(1e-8)).clamp(-0.19 * self.radius, 0.19 * self.radius)
    }
}

// Return an editable island connected to the bridge of the nose. A vertex
// touching a silhouette, a hidden face, an open edge or another part is pinned.
fn island(src: &Analysis, hits: &[Hit], frame: &Frame, f: &Features) -> Check<Vec<bool>> {
    let ids = &src.topology.canonical;
    let mut visible = vec![false; src.faces.len()];
    for h in hits {
        if h.face != usize::MAX {
            visible[h.face] = true;
        }
    }
    let mut allowed = vec![true; ids.len()];
    for (edge, _) in &src.topology.defects {
        for &v in edge {
            allowed[v as usize] = false;
        }
    }
    for (i, &face) in src.faces.iter().enumerate() {
        let n = normal(&src.points, face);
        if !visible[i] || n[2] < 0.20 * len(n) || src.topology.labels[i] != src.topology.largest {
            for j in face {
                allowed[ids[j as usize] as usize] = false;
            }
        }
    }
    let mut seed = None;
    let mut nearest = 0.17;
    for (i, &[x, y, _]) in src.points.iter().enumerate() {
        if ids[i] as usize != i {
            continue;
        }
        let q = f.local([x as f64, y as f64]);
        let [u, v, _] = frame.pixel(src.points[i], Camera::Front);
        allowed[i] &= q[0].abs() < 0.98
            && q[1] > -0.41
            && q[1] < f.anchors[6][1]
            && (1.0..383.).contains(&u)
            && (1.0..383.).contains(&v);
        let d = distance(q, [0., 0.19]);
        if allowed[i] && d < nearest {
            seed = Some(i);
            nearest = d;
        }
    }
    let graph = neighbors(src);
    let mut stack = vec![seed.ok_or("No clear front surface at the nose bridge.")?];
    let mut selected = vec![false; ids.len()];
    while let Some(i) = stack.pop() {
        if selected[i] {
            continue;
        }
        selected[i] = true;
        for &j in &graph[i] {
            if allowed[j] && !selected[j] {
                stack.push(j);
            }
        }
    }
    for p in [
        midpoint(f.anchors[0], f.anchors[1]),
        midpoint(f.anchors[2], f.anchors[3]),
        midpoint(f.anchors[4], f.anchors[5]),
    ] {
        if !src.points.iter().enumerate().any(|(i, &[x, y, _])| {
            selected[i] && distance(p, f.local([x as f64, y as f64])) < 0.135
        }) {
            return Err("An eye or lip is obscured or too coarse for this sculpt.");
        }
    }
    Ok(ids.iter().map(|&id| selected[id as usize]).collect())
}

// Split an edge only when both ends are editable. Each face therefore has
// zero, one or three split edges. UV charts keep distinct midpoint indices.
fn refine(mesh: &mut Surface, inside: &mut Vec<bool>) -> Check<()> {
    let mut midpoints = HashMap::new();
    for face in std::mem::take(&mut mesh.faces) {
        let [a, b, c] = face;
        let mut mids = [None; 3];
        for i in 0..3 {
            let (u, v) = (face[i], face[(i + 1) % 3]);
            if inside[u as usize] && inside[v as usize] {
                let m = *midpoints.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    inside.push(true);
                    mesh.interpolate([u, v, v], [0.5, 0.5, 0.], [0.; 3])
                });
                mids[i] = Some(m);
            }
        }
        if let [Some(x), Some(y), Some(z)] = mids {
            mesh.faces
                .extend([[a, x, z], [x, b, y], [y, c, z], [x, y, z]]);
        } else if let Some(i) = mids.iter().position(Option::is_some) {
            let m = mids[i].unwrap();
            let [u, v, w] = [face[i], face[(i + 1) % 3], face[(i + 2) % 3]];
            mesh.faces.extend([[u, m, w], [m, v, w]]);
        } else {
            mesh.faces.push(face);
        }
        if mesh.points.len() > 1_000_000 || mesh.faces.len() > 2_000_000 || midpoints.len() > 80_000
        {
            return Err("Face subdivision exceeds the editing budget. Reduce detail.");
        }
    }
    Ok(())
}

fn pack(src: &Analysis, mesh: &Surface, inside: &[bool]) -> Check<Vec<u8>> {
    let views = &src.doc["bufferViews"];
    let image = view(&views[2], src.bin)?;
    let mut data = view(&views[0], src.bin)?.to_vec();
    data.resize(mesh.points.len() * 32, 0);
    // Average normals at shared positions even where the texture chart splits.
    let mut ns: HashMap<[u32; 3], V> = HashMap::new();
    let key = |i: usize| mesh.points[i].map(|x| if x == 0. { 0 } else { x.to_bits() });
    for &face in &mesh.faces {
        let n = normal(&mesh.points, face);
        for id in face {
            let i = id as usize;
            if inside[i] {
                let sum = ns.entry(key(i)).or_default();
                for j in 0..3 {
                    sum[j] += n[j];
                }
            }
        }
    }
    for (i, v) in data.chunks_exact_mut(32).enumerate() {
        if !inside[i] {
            continue;
        }
        let n = ns[&key(i)];
        let l = len(n);
        if l == 0. {
            return Err("Invalid normal in face sculpt.");
        }
        for (chunk, x) in v.chunks_exact_mut(4).zip(
            mesh.points[i]
                .into_iter()
                .chain(n.map(|x| (x / l) as f32))
                .chain(mesh.uv[i]),
        ) {
            chunk.copy_from_slice(&x.to_le_bytes());
        }
    }
    let (lo, hi) = bounds(&mesh.points);
    let indices = mesh
        .faces
        .iter()
        .flatten()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    cleanup::pack(src.doc.clone(), data, indices, Some(image), lo, hi)
}

fn compare_views(src: &Analysis, frame: &Frame, pivot: V) -> Check<Vec<Views>> {
    [0_f64, 35., -35., 90., -90.]
        .into_iter()
        .map(|angle| {
            let (s, c) = angle.to_radians().sin_cos();
            let points: Vec<_> = src
                .points
                .iter()
                .map(|p| {
                    let [x, _, z] = sub(p.map(f64::from), pivot);
                    [
                        (pivot[0] + x * c - z * s) as f32,
                        p[1],
                        (pivot[2] + x * s + z * c) as f32,
                    ]
                })
                .collect();
            let hits = raster(src, &points, frame, Camera::Front, None)?;
            let [clay, wire, color] = shade(src, &points, &hits, |_, _| {})?;
            let encode = |im| texture::encode(im).map(|v| STANDARD.encode(v));
            Ok(Views {
                source: String::new(),
                clay: encode(&clay)?,
                wire: encode(&wire)?,
                color: encode(&color)?,
            })
        })
        .collect()
}

struct Prepared {
    result: Vec<u8>,
    features: Features,
    inside: Vec<bool>,
    frame: Frame,
    pivot: V,
    moved: usize,
    max_depth: f64,
    shape: Option<ShapeReport>,
}

impl Guides {
    fn prepare(&self, bytes: &[u8], image: &[u8], r: Relief) -> Check<Prepared> {
        let strengths = [r.eyes, r.nose, r.lips, r.cheeks];
        if r.detail > 2
            || strengths.iter().any(|v| !(0.0..=1.).contains(v))
            || strengths.iter().all(|&v| v == 0.)
        {
            return Err("Use detail 0–2 and at least one nonzero feature strength from 0 to 1.");
        }
        let (fit, src, hits) = self.registration(bytes, image)?;
        let frame = crop_frame(&src.points, self.crop)?;
        let mut f = Features::new(&fit, self, &frame, r.head.is_some_and(|h| h.match_front))?;
        let mut inside = island(&src, &hits, &frame, &f)?;
        let mut mesh = Surface::load(&src)?;
        let base = Base::new(&src, &inside, f.spacing)?;
        for _ in 0..r.detail {
            refine(&mut mesh, &mut inside)?;
        }
        let original = mesh.points.clone();
        let mut moved = 0;
        let mut max_depth = 0_f64;
        for (i, p) in mesh.points.iter_mut().enumerate() {
            if !inside[i] {
                continue;
            }
            let q = f.local([p[0] as f64, p[1] as f64]);
            let (relief, blend) = f.depth(q, r);
            let depth = relief + blend * base.correction(original[i].map(f64::from)) / f.spacing;
            if depth.abs() < 1e-5 {
                continue;
            }
            if depth.abs() > 0.14 {
                return Err("Excessive facial depth. Reduce strength.");
            }
            p[2] = (p[2] as f64 + depth * f.spacing) as f32;
            max_depth = max_depth.max(depth.abs());
            moved += 1;
        }
        if moved < 8 {
            return Err("Too few editable vertices. Check crop and feature placement.");
        }
        for &face in &mesh.faces {
            if !face.iter().any(|&v| inside[v as usize]) {
                continue;
            }
            let a = normal(&original, face);
            let b = normal(&mesh.points, face);
            if dot(a, b) <= 0.45 * len(a) * len(b) || !(0.45..=2.2).contains(&(len(b) / len(a))) {
                return Err("A triangle would fold or stretch too far. Reduce feature strength.");
            }
        }
        let result = pack(&src, &mesh, &inside)?;
        let edited = read(&result)?;
        let qa = &src.topology;
        let qb = &edited.topology;
        if qa.boundary != qb.boundary
            || qa.winding != qb.winding
            || qa.non_manifold != qb.non_manifold
            || qa.components != qb.components
            || qa.degenerate != qb.degenerate
            || edited
                .report
                .quality
                .as_ref()
                .is_none_or(|q| q.texture_issue.is_some())
        {
            return Err("Face sculpt changed mesh diagnostics. No copy was saved.");
        }
        // Compare the identical refined connectivity before and after the depth
        // edit. Crossing another visible sheet would change the winner.
        let pre = raster(&edited, &original, &frame, Camera::Front, None)?;
        let post = raster(&edited, &edited.points, &frame, Camera::Front, None)?;
        if pre.iter().zip(&post).any(|(a, b)| {
            a.face != b.face
                && (a.face == usize::MAX
                    || b.face == usize::MAX
                    || !edited.faces[a.face]
                        .iter()
                        .any(|v| edited.faces[b.face].contains(v)))
        }) {
            return Err("Face depth changed front visibility. Reduce strength.");
        }
        let pivot = [
            f.origin[0],
            f.origin[1],
            fit.anchors[1].as_ref().unwrap().position[2],
        ];
        let (result, shape) = if let Some(head) = r.head {
            let (bytes, report) = head.apply(&edited, &mut f, self, &frame, pivot, &original)?;
            moved = report.moved;
            max_depth = report.max_depth;
            (bytes, Some(report))
        } else {
            (result, None)
        };
        Ok(Prepared {
            result,
            features: f,
            inside,
            frame,
            pivot,
            moved,
            max_depth,
            shape,
        })
    }

    pub fn sculpt(&self, bytes: &[u8], image: &[u8], r: Relief) -> Check<Sculpt> {
        if r.eye_style.is_some() {
            return Err(
                "Illustrated eyes require an expression rig. Use expression-rig or remove eye_style.",
            );
        }
        let Prepared {
            result,
            frame,
            pivot,
            moved,
            max_depth,
            shape,
            ..
        } = self.prepare(bytes, image, r)?;
        let src = read(bytes)?;
        let edited = read(&result)?;
        Ok(Sculpt {
            moved,
            added: edited.points.len() - src.points.len(),
            triangles: edited.faces.len(),
            max_depth_percent: max_depth * 100.,
            shape,
            before: compare_views(&src, &frame, pivot)?,
            after: compare_views(&edited, &frame, pivot)?,
            bytes: result,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_subdivision_keeps_winding_and_separate_uv_charts() {
        // Each triangle uses a distinct copy of the diagonal.
        let mut m = Surface {
            points: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
            ],
            uv: vec![
                [0., 0.],
                [0.2, 0.],
                [0.2, 0.2],
                [0.5, 0.5],
                [0.7, 0.7],
                [0.5, 0.7],
            ],
            faces: vec![[0, 1, 2], [3, 4, 5]],
        };
        let mut mask = vec![true, false, true, true, true, true];
        refine(&mut m, &mut mask).unwrap();
        assert_eq!(m.faces.len(), 6);
        assert_eq!(m.points[6], m.points[7]);
        assert_ne!(m.uv[6], m.uv[7]);
        refine(&mut m, &mut mask).unwrap();
        assert_eq!(m.points.len(), mask.len());
        assert!(m.faces.iter().all(|&f| normal(&m.points, f)[2] > 0.));
        let q = crate::topology::analyze(&m.points, &m.faces);
        assert_eq!((q.winding, q.non_manifold, q.components), (0, 0, 1));
        assert!(q.defects.iter().all(|(e, _)| e.iter().all(|&i| {
            let [x, y, _] = m.points[i as usize];
            x == 0. || x == 1. || y == 0. || y == 1.
        })));
    }

    #[test]
    fn feature_profiles_have_rims_and_locked_boundaries() {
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
        let r = Relief::default();
        let z = |x, y| f.depth([x, y], r).0;
        for x in [-0.5, 0.5] {
            assert!(z(x, -0.073) > z(x, -0.14));
            assert!(z(x, 0.118) > z(x, 0.18));
        }
        assert!(z(0., 0.48) > z(0., 0.59));
        assert!(z(0., 0.8) < z(0., 0.75) && z(0., 0.8) < z(0., 0.86));
        for p in [[1., 0.], [-1., 0.], [0., -0.4], [0., 1.2]] {
            assert_eq!(f.depth(p, r), (0., 0.));
        }
    }
}
