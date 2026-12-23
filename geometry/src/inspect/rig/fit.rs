//! Estimate pivots on an upright, front-facing character in a relaxed A pose.
use super::super::Analysis;
use super::{Bone, Check, Rig, V, bounds, supported_mesh};

#[derive(Clone, Copy)]
struct Section {
    left: f64,
    right: f64,
    back: f64,
    front: f64,
    y: f64,
}
impl Section {
    fn center(self) -> V {
        [
            (self.left + self.right) * 0.5,
            self.y,
            (self.front + self.back) * 0.5,
        ]
    }
}

// Intersect triangles rather than binning vertices: sampling density and UV
// seams should not pull a pivot toward the more densely tessellated side.
fn sections<const N: usize>(mesh: &Analysis, y: f64, height: f64, gap: f64) -> Check<[Section; N]> {
    let mut spans = Vec::new();
    for face in &mesh.faces {
        let points = face.map(|i| mesh.points[i as usize].map(f64::from));
        let mut hits = (0..3).filter_map(|i| {
            let a = points[i];
            let b = points[(i + 1) % 3];
            if (a[1] < y) == (b[1] < y) {
                return None;
            }
            let t = (y - a[1]) / (b[1] - a[1]);
            Some([a[0] + t * (b[0] - a[0]), a[2] + t * (b[2] - a[2])])
        });
        if let (Some(a), Some(b)) = (hits.next(), hits.next()) {
            spans.push(Section {
                left: a[0].min(b[0]),
                right: a[0].max(b[0]),
                back: a[1].min(b[1]),
                front: a[1].max(b[1]),
                y,
            });
        }
    }
    spans.sort_unstable_by(|a, b| a.left.total_cmp(&b.left));
    let mut groups: Vec<Section> = Vec::new();
    for s in spans {
        if let Some(last) = groups
            .last_mut()
            .filter(|g| s.left <= g.right + height * gap)
        {
            last.right = last.right.max(s.right);
            last.back = last.back.min(s.back);
            last.front = last.front.max(s.front);
        } else {
            groups.push(s);
        }
    }
    groups.retain(|g| g.right - g.left > height * 0.008 && g.front - g.back > height * 0.008);
    groups.try_into().map_err(|_| "Ambiguous cross-section. Use an upright A pose with separate arms and legs or place joints manually")
}

impl Rig {
    pub fn fit(source: &[u8]) -> Check<Self> {
        let mesh = supported_mesh(source)?;
        let (lo, hi) = bounds(&mesh.points);
        let size = |i: usize| hi[i] as f64 - lo[i] as f64;
        let h = size(1);
        if h <= 0.
            || !(0.32..=0.95).contains(&(size(0) / h))
            || !(0.07..=0.5).contains(&(size(2) / h))
        {
            return Err("Expected a Y-up, +Z-facing humanoid in a relaxed A pose");
        }
        let y = |fraction: f64| lo[1] as f64 + h * fraction;
        let [head] = sections(&mesh, y(0.90), h, 0.003)?;
        let [shoulders] = sections(&mesh, y(0.775), h, 0.003)?;
        let [left, torso, right] = sections(&mesh, y(0.64), h, 0.003)?;
        let elbows = [left, right];
        let [left, _, right] = sections(&mesh, y(0.535), h, 0.003)?;
        let wrists = [left, right];
        // Allow disconnected finger silhouettes within each hand.
        let [left, _, right] = sections(&mesh, y(0.50), h, 0.02)?;
        let hands = [left, right];
        let [pelvis] = sections(&mesh, y(0.435), h, 0.003)?;
        let knees: [Section; 2] = sections(&mesh, y(0.225), h, 0.003)?;
        let ankles: [Section; 2] = sections(&mesh, y(0.075), h, 0.003)?;
        let feet: [Section; 2] = sections(&mesh, y(0.025), h, 0.003)?;
        let mut hips = pelvis.center();
        hips[1] = y(0.42);
        let chest = torso.center();
        let mut neck = shoulders.center();
        neck[1] = y(0.79);
        let mut crown = head.center();
        crown[1] = y(0.97);
        let mut rig = Self {
            source: crate::checksum(source),
            blend: h * 0.0225,
            bones: Vec::new(),
        };
        let mut add = |name: &str, parent, start, end, bend| {
            let id = rig.bones.len();
            rig.bones.push(Bone {
                name: name.to_owned(),
                parent,
                start,
                end,
                bend,
            });
            Some(id)
        };
        let root = add("hips", None, hips, chest, None);
        let spine = add("chest", root, chest, neck, None);
        add("head", spine, neck, crown, None);
        for (i, side) in ["negativeX", "positiveX"].iter().enumerate() {
            let sign = if i == 0 { -1. } else { 1. };
            let elbow = elbows[i].center();
            let wrist = wrists[i].center();
            let knee = knees[i].center();
            let ankle = ankles[i].center();
            let mut toe = feet[i].center();
            toe[2] = feet[i].front * 0.8 + feet[i].back * 0.2;
            let mut shoulder = shoulders.center();
            shoulder[0] += sign * 0.38 * (shoulders.right - shoulders.left);
            let mut hip = hips;
            hip[0] += sign * 0.25 * (pelvis.right - pelvis.left);
            if sign * (elbow[0] - shoulder[0]) < h * 0.015
                || sign * (wrist[0] - elbow[0]) < h * 0.01
                || sign * (knee[0] - hips[0]) < h * 0.02
                || sign * (ankle[0] - hips[0]) < h * 0.02
                || toe[2] <= ankle[2]
            {
                return Err(
                    "Ambiguous limb direction. Check pose and +Z front or use a manual rig",
                );
            }
            let arm = add(&format!("{side}Arm"), spine, shoulder, elbow, None);
            let forearm = add(
                &format!("{side}Forearm"),
                arm,
                elbow,
                wrist,
                Some(h * 0.075),
            );
            add(
                &format!("{side}Hand"),
                forearm,
                wrist,
                hands[i].center(),
                None,
            );
            let thigh = add(&format!("{side}Thigh"), root, hip, knee, None);
            let shin = add(&format!("{side}Shin"), thigh, knee, ankle, Some(h * 0.105));
            add(&format!("{side}Foot"), shin, ankle, toe, None);
        }
        rig.validate(&mesh.points)?;
        Ok(rig)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;

    // Sparse rectangular sections, including asymmetric arm slopes. None of
    // the arm vertices lie at the elbow or wrist sample heights.
    fn mannequin() -> Mesh {
        let mut mesh = Mesh {
            positions: vec![],
            triangles: vec![],
        };
        let mut tube = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
            let base = mesh.positions.len() as u32;
            for (x, y) in [(x0, y0), (x1, y1)] {
                for (dx, z) in [(-r, -r), (r, -r), (r, r), (-r, r)] {
                    mesh.positions.push([x + dx, y, z]);
                }
            }
            for i in 0..4 {
                let a = base + i;
                let b = base + (i + 1) % 4;
                mesh.triangles.extend([[a, b, a + 4], [a + 4, b, b + 4]]);
            }
        };
        tube(0., 0.38, 0., 0.80, 0.10);
        tube(0., 0.80, 0., 1., 0.07);
        for side in [-1., 1.] {
            tube(side * 0.07, 0., side * 0.07, 0.38, 0.04);
            tube(
                if side < 0. { -0.24 } else { 0.22 },
                0.46,
                side * 0.10,
                0.77,
                0.026,
            );
        }
        mesh
    }

    #[test]
    fn fit_tracks_scale_translation_and_asymmetric_arm_sections() {
        let mut model = mannequin();
        let source = model.glb();
        let rig = Rig::fit(&source).unwrap();
        assert_eq!(rig.bones.len(), 15);
        assert!(rig.bones[4].start[0].abs() > rig.bones[10].start[0]);
        let replay: Rig = serde_json::from_slice(&serde_json::to_vec(&rig).unwrap()).unwrap();
        let bytes = replay.bind(&source).unwrap();
        assert_eq!(bytes, rig.bind(&source).unwrap());
        assert!(Rig::fit(&bytes).is_err());
        let offset = [3., -2., 0.5];
        for p in &mut model.positions {
            *p = std::array::from_fn(|k| p[k] * 4. + offset[k]);
        }
        let moved = Rig::fit(&model.glb()).unwrap();
        for (a, b) in rig.bones.iter().zip(&moved.bones) {
            for (k, d) in offset.iter().enumerate() {
                assert!((a.start[k] * 4. + f64::from(*d) - b.start[k]).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn reject_missing_arm_and_sideways_input() {
        let mut model = mannequin();
        model.triangles.truncate(model.triangles.len() - 8);
        assert!(Rig::fit(&model.glb()).is_err());
        let mut model = mannequin();
        for p in &mut model.positions {
            p.swap(0, 1);
        }
        assert!(Rig::fit(&model.glb()).is_err());
    }
}
