//! Bounded head proportions and independent orthographic profile marks.
//! All shape fields are evaluated in the eye-aligned coordinate system.
use super::*;

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Head {
    pub match_front: bool,
    pub cheek_width: f64,
    pub jaw_width: f64,
    pub length: f64,
    pub profile: Option<Profile>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub size: [u32; 2],
    pub facing_left: bool,
    // Eye-level bridge, nose tip, lip seam, prominence of the chin.
    pub marks: [XY; 4],
}

#[derive(Serialize)]
pub struct ShapeReport {
    pub moved: usize,
    pub max_depth: f64,
    pub mouth_height: f64,
    pub chin_height: f64,
    pub profile_before_px: Option<[f64; 3]>,
    pub profile_after_px: Option<[f64; 3]>,
    /// Isotropic scale and translation into the matching profile preview.
    pub overlay: Option<[f64; 3]>,
}

struct SideFit {
    rows: [f64; 4],
    offsets: [f64; 4],
    pixels: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn features() -> Features {
        Features {
            origin: [0.; 2],
            axis: [1., 0.],
            spacing: 1.,
            anchors: [
                [-0.75, 0.],
                [-0.25, 0.],
                [0.25, 0.],
                [0.75, 0.],
                [-0.23, 0.7],
                [0.23, 0.7],
                [0., 1.1],
            ],
        }
    }
    const SIDE: Profile = Profile {
        size: [512; 2],
        facing_left: true,
        marks: [[120., 100.], [102., 140.], [116., 170.], [130., 195.]],
    };
    #[test]
    fn mirror_translation_and_scale_preserve_profile() {
        let a = SIDE.register(&features()).unwrap();
        let b = Profile {
            facing_left: false,
            marks: SIDE.marks.map(|[x, y]| [500. - 2. * x, 10. + 2. * y]),
            ..SIDE
        }
        .register(&features())
        .unwrap();
        assert_eq!(a.rows, b.rows);
        assert_eq!(a.offsets, b.offsets);
        assert_eq!(a.pixels * 2., b.pixels);
        assert_eq!(a.change([5., 3., 2.], 0., 0., 1.1), 0.);
        assert_eq!(a.change([5., 3., 2.], 0., 0.4, 1.1), 0.05);
        assert_eq!(a.change([5., 3., 2.], 0., 1.3, 1.1), 0.);
    }
    #[test]
    fn reject_wrong_direction_invalid_coordinates_and_short_profiles() {
        assert!(
            Profile {
                facing_left: false,
                ..SIDE
            }
            .register(&features())
            .is_err()
        );
        for (i, p) in [
            (0, [120., 162.]),
            (1, [f64::NAN, 120.]),
            (3, [100., 240.]),
            (2, [512., 160.]),
            (1, [102., 170.]),
        ] {
            let mut profile = SIDE;
            profile.marks[i] = p;
            assert!(profile.register(&features()).is_err());
        }
        let settings: Relief =
            serde_json::from_str(include_str!("../../../../../../examples/relief.json")).unwrap();
        assert!(settings.head.is_none());
    }
}

impl Profile {
    fn register(self, f: &Features) -> Check<SideFit> {
        let [bridge, _, lips, _] = self.marks;
        let h = lips[1] - bridge[1];
        if self.size.iter().any(|d| !(16..=8192).contains(d))
            || self
                .marks
                .iter()
                .any(|p| (0..2).any(|i| !(0.0..self.size[i] as f64).contains(&p[i])))
            || h < 12.
        {
            return Err("Mark a larger profile with the bridge at eye level and lips below it.");
        }
        let mouth = midpoint(f.anchors[4], f.anchors[5])[1];
        let pixels = h / mouth;
        let rows = self.marks.map(|p| (p[1] - bridge[1]) / pixels);
        let sign = if self.facing_left { -1. } else { 1. };
        let offsets = self.marks.map(|p| sign * (p[0] - bridge[0]) / pixels);
        if rows.windows(2).any(|pair| pair[1] - pair[0] < 0.12)
            || rows[3] > f.anchors[6][1] + 0.025
            || offsets[1] <= 0.
            || offsets[1] > 0.55
        {
            return Err(
                "Check profile direction and mark the bridge, tip, lip seam and chin pad from top to bottom.",
            );
        }
        Ok(SideFit {
            rows,
            offsets,
            pixels,
        })
    }
}

// Intersect the visible central surface at an exact height. The maximum
// depth at this point is independent of crop resolution and triangle density.
fn depths(mesh: &Surface, enabled: &[bool], f: &Features, rows: [f64; 4]) -> Check<[f64; 4]> {
    let [mx, my] = midpoint(f.anchors[4], f.anchors[5]);
    let samples = rows.map(|y| [mx * (y / my).min(1.), y]);
    let mut result = [f64::NEG_INFINITY; 4];
    let local: Vec<_> = mesh
        .points
        .iter()
        .map(|p| f.local([p[0] as f64, p[1] as f64]))
        .collect();
    let cross = |a: XY, b: XY, p: XY| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    for &face in &mesh.faces {
        let ids = face.map(|i| i as usize);
        if !ids.iter().all(|&i| enabled[i]) {
            continue;
        }
        let [a, b, c] = ids.map(|i| local[i]);
        let det = cross(a, b, c);
        if det >= -1e-12 {
            continue;
        }
        for (k, p) in samples.iter().copied().enumerate() {
            let w = [
                cross(b, c, p) / det,
                cross(c, a, p) / det,
                cross(a, b, p) / det,
            ];
            if w.iter().all(|&v| v >= -1e-7) {
                result[k] =
                    result[k].max(dot(w, ids.map(|i| mesh.points[i][2] as f64)) / f.spacing);
            }
        }
    }
    if result.iter().any(|v| !v.is_finite()) {
        return Err("A profile sample missed the face. Check the chin pad and front guides.");
    }
    Ok(result)
}

impl SideFit {
    fn errors(&self, z: [f64; 4]) -> [f64; 3] {
        std::array::from_fn(|i| (self.offsets[i + 1] - (z[i + 1] - z[0])) * self.pixels)
    }
    fn change(&self, errors: [f64; 3], x: f64, y: f64, chin: f64) -> f64 {
        // End the profile edit at the chin, before it can push the
        // underside of a separate head through the neck.
        let end = chin + 0.06;
        let knots = [0., self.rows[1], self.rows[2], self.rows[3], end];
        let v = [0., errors[0], errors[1], errors[2], 0.];
        for i in 0..4 {
            if y >= knots[i] && y < knots[i + 1] {
                let t = smooth((y - knots[i]) / (knots[i + 1] - knots[i]));
                // The tip is narrower than the lips and chin pad.
                let w = [0.35, 0.35, 0.68, 0.82, 0.82];
                let spread = |j: usize| smooth(1. - x.abs() / w[j]);
                return ((1. - t) * v[i] * spread(i) + t * v[i + 1] * spread(i + 1)) / self.pixels;
            }
        }
        0.
    }
}

impl Head {
    fn shifts(self, f: &Features, guides: &Guides) -> Check<XY> {
        if [self.cheek_width, self.jaw_width, self.length]
            .iter()
            .any(|v| !(-0.12..=0.12).contains(v))
        {
            return Err("Keep head adjustments within 12%.");
        }
        let mouth = midpoint(f.anchors[4], f.anchors[5])[1];
        let chin = f.anchors[6][1];
        let mut shifts = [mouth * self.length, chin * self.length];
        if self.match_front {
            let a = guides.anchors.map(|p| p.unwrap().reference);
            let l = midpoint(a[0], a[1]);
            let r = midpoint(a[2], a[3]);
            let d = distance(l, r);
            if d < 12. {
                return Err("Use a larger front image for proportion fitting.");
            }
            let center = midpoint(l, r);
            let height = |q: XY| {
                ((q[1] - center[1]) * (r[0] - l[0]) - (q[0] - center[0]) * (r[1] - l[1])) / (d * d)
            };
            shifts[0] += height(midpoint(a[4], a[5])) - mouth;
            shifts[1] += height(a[6]) - chin;
        }
        if shifts[0].abs() > 0.16
            || shifts[1].abs() > 0.21
            || mouth + shifts[0] < 0.42
            || chin + shifts[1] - mouth - shifts[0] < 0.18
            || (shifts[1] - shifts[0]).abs() > 0.30 * (chin - mouth)
        {
            return Err(
                "Lower-face proportions are too far apart. Reduce length or disable front matching.",
            );
        }
        Ok(shifts)
    }

    pub(super) fn apply(
        self,
        src: &Analysis,
        f: &mut Features,
        guides: &Guides,
        frame: &Frame,
        pivot: V,
        original: &[[f32; 3]],
    ) -> Check<(Vec<u8>, ShapeReport)> {
        let shifts = self.shifts(f, guides)?;
        let [mx, my] = midpoint(f.anchors[4], f.anchors[5]);
        let chin = f.anchors[6][1];
        let mut mesh = Surface::load(src)?;
        let mut enabled = vec![false; mesh.points.len()];
        for (&face, &label) in mesh.faces.iter().zip(&src.topology.labels) {
            if label == src.topology.largest {
                for v in face {
                    enabled[v as usize] = true;
                }
            }
        }
        let detached = mesh
            .points
            .iter()
            .zip(&enabled)
            .all(|(p, active)| !active || f.local([p[0] as f64, p[1] as f64])[1] < chin + 0.4);
        for (edge, _) in &src.topology.defects {
            for &i in edge {
                enabled[i as usize] = false;
            }
        }
        for (i, &canonical) in src.topology.canonical.iter().enumerate() {
            enabled[i] = enabled[canonical as usize];
        }
        let [a, b] = f.axis;
        let gate = |z: f64| smooth((z - pivot[2] + 1.05 * f.spacing) / (0.63 * f.spacing));
        for (i, p) in mesh.points.iter_mut().enumerate() {
            if !enabled[i] {
                continue;
            }
            let [x, y] = f.local([p[0] as f64, p[1] as f64]);
            if y <= 0.1 || y >= chin + 0.4 || x.abs() >= 1.75 {
                continue;
            }
            let side = smooth((x.abs() - 0.35) / 0.65) * smooth((1.75 - x.abs()) / 0.45);
            let lower = smooth((y - 0.32 * chin) / (0.43 * chin));
            let width = (1. - lower) * self.cheek_width + lower * self.jaw_width;
            // A separate head can shorten all the way to the underside.
            // On a connected model fade the edit out towards the neck.
            let front = if detached {
                1.
            } else {
                gate(p[2] as f64) * smooth((chin + 0.4 - y) / 0.4)
            };
            let dx = x
                * side
                * width
                * smooth((y - 0.1) / 0.38)
                * smooth((chin + 0.4 - y) / 0.52)
                * smooth((p[2] as f64 - pivot[2] + 1.65 * f.spacing) / (0.75 * f.spacing));
            let lift = if y < my {
                shifts[0] * smooth((y - 0.1) / (my - 0.1))
            } else {
                shifts[0] + (shifts[1] - shifts[0]) * smooth((y - my) / (chin - my))
            };
            let dy = lift * front * smooth((1.35 - x.abs()) / 0.65);
            p[0] = (p[0] as f64 + f.spacing * (a * dx + b * dy)) as f32;
            p[1] = (p[1] as f64 + f.spacing * (b * dx - a * dy)) as f32;
        }
        for i in [4, 5, 6] {
            f.anchors[i][1] += shifts[usize::from(i == 6)];
        }
        let mut report = ShapeReport {
            moved: 0,
            max_depth: 0.,
            mouth_height: my + shifts[0],
            chin_height: chin + shifts[1],
            profile_before_px: None,
            profile_after_px: None,
            overlay: None,
        };
        if let Some(profile) = self.profile {
            let fit = profile.register(f)?;
            let errors = fit.errors(depths(&mesh, &enabled, f, fit.rows)?);
            if errors.iter().any(|v| v.abs() > 0.20 * fit.pixels) {
                return Err(
                    "Profile requires more than 20% of eye spacing. Check the bridge, side scale and direction.",
                );
            }
            let before = raster(src, &mesh.points, frame, Camera::Front, None)?;
            for (i, p) in mesh.points.iter_mut().enumerate() {
                if !enabled[i] {
                    continue;
                }
                let [x, y] = f.local([p[0] as f64, p[1] as f64]);
                let dx = x - mx * (y / report.mouth_height).clamp(0., 1.);
                let dz = fit.change(errors, dx, y, report.chin_height) * gate(p[2] as f64);
                p[2] = (p[2] as f64 + dz * f.spacing) as f32;
            }
            let after = raster(src, &mesh.points, frame, Camera::Front, None)?;
            if before.iter().zip(after).any(|(a, b)| {
                a.face != b.face
                    && (a.face == usize::MAX
                        || b.face == usize::MAX
                        || !src.faces[a.face]
                            .iter()
                            .any(|v| src.faces[b.face].contains(v)))
            }) {
                return Err("Profile would cross a visible surface. Check the side marks.");
            }
            let fitted = depths(&mesh, &enabled, f, fit.rows)?;
            let residual = fit.errors(fitted);
            if residual.iter().any(|v| v.abs() > 0.035 * fit.pixels) {
                return Err(
                    "The side guides are outside the editable face. Check the chin height.",
                );
            }
            report.profile_before_px = Some(errors);
            report.profile_after_px = Some(residual);
            let sign = if profile.facing_left { -1. } else { 1. };
            let bridge = [
                pivot[0] + sign * (fitted[0] * f.spacing - pivot[2]),
                pivot[1],
                pivot[2],
            ];
            let [x, y, _] = frame.pixel(bridge.map(|n| n as f32), Camera::Front);
            let scale = f.spacing * 0.91 * SIZE as f64 / (frame.span * fit.pixels);
            report.overlay = Some([
                scale,
                x - scale * profile.marks[0][0],
                y - scale * profile.marks[0][1],
            ]);
        }
        let changed: Vec<_> = mesh
            .points
            .iter()
            .zip(&src.points)
            .map(|(a, b)| a != b)
            .collect();
        for (p, q) in mesh.points.iter().zip(original) {
            if p != q {
                report.moved += 1;
            }
            report.max_depth = report
                .max_depth
                .max((p[2] as f64 - q[2] as f64).abs() / f.spacing);
        }
        for &tri in &mesh.faces {
            if !tri.iter().any(|&i| changed[i as usize]) {
                continue;
            }
            let n = normal(&src.points, tri);
            let m = normal(&mesh.points, tri);
            if !(0.42..=2.3).contains(&(len(m) / len(n))) || dot(n, m) <= 0.40 * len(m) * len(n) {
                return Err(
                    "Head adjustment would fold or overstretch a triangle. Reduce the adjustment.",
                );
            }
        }
        let bytes = pack(src, &mesh, &changed)?;
        let edited = read(&bytes)?;
        let (p, q) = (&src.topology, &edited.topology);
        if p.boundary != q.boundary
            || p.winding != q.winding
            || p.non_manifold != q.non_manifold
            || p.components != q.components
            || p.degenerate != q.degenerate
        {
            return Err("Head adjustment changed topology. Reduce the adjustment.");
        }
        Ok((bytes, report))
    }
}
