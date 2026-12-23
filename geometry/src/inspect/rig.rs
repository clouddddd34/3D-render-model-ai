use super::{
    Check, cleanup,
    math::{V, bounds, dot, sub},
    read,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
mod fit;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    source: String,
    blend: f64,
    bones: Vec<Bone>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Bone {
    name: String,
    parent: Option<usize>,
    start: V,
    end: V,
    #[serde(skip_serializing_if = "Option::is_none")]
    bend: Option<f64>,
}

impl Bone {
    fn distance_squared(&self, point: V) -> f64 {
        let axis = sub(self.end, self.start);
        let offset = sub(point, self.start);
        let t = (dot(offset, axis) / dot(axis, axis)).clamp(0., 1.);
        let delta = sub(offset, axis.map(|x| x * t));
        dot(delta, delta)
    }
}

impl Rig {
    fn validate(&self, points: &[[f32; 3]]) -> Check<()> {
        let (lo, hi) = bounds(points);
        let span = (0..3)
            .map(|k| hi[k] as f64 - lo[k] as f64)
            .fold(0., f64::max);
        if !(2..=64).contains(&self.bones.len())
            || span == 0.
            || !(0.0001..=0.25).contains(&(self.blend / span))
        {
            return Err("Expected 2 to 64 bones and a blend width of 0.01% to 25% of mesh extent");
        }
        for (i, b) in self.bones.iter().enumerate() {
            if b.parent.is_none() != (i == 0)
                || b.parent.is_some_and(|p| p >= i)
                || b.name.trim().is_empty()
                || self.bones[..i].iter().any(|x| x.name == b.name)
            {
                return Err("Use unique bone names and one root with parents before children");
            }
            let axis = sub(b.end, b.start);
            if dot(axis, axis) < (span * 1e-6).powi(2)
                || [b.start, b.end]
                    .iter()
                    .any(|p| (0..3).any(|k| !(lo[k] as f64..=hi[k] as f64).contains(&p[k])))
            {
                return Err("Bone endpoints must be distinct and inside mesh bounds");
            }
            if let Some(width) = b.bend {
                let parent = &self.bones[b.parent.ok_or("A root cannot bend against a parent")?];
                if parent.end != b.start || !(0.0001..=0.25).contains(&(width / span)) {
                    return Err(
                        "Bend requires a shared pivot and a positive transition width up to 25% of extent",
                    );
                }
            }
        }
        Ok(())
    }

    // Keep the four closest rest segments. Subtract the minimum before
    // exponentiation so even vertices far from the skeleton have a weight.
    fn influences(&self, point: V) -> [(u8, f32); 4] {
        let mut nearest = [(f64::INFINITY, 0u8); 4];
        for (id, b) in self.bones.iter().enumerate() {
            let mut candidate = (b.distance_squared(point), id as u8);
            for slot in &mut nearest {
                if candidate < *slot {
                    std::mem::swap(slot, &mut candidate);
                }
            }
        }
        let mut weights =
            nearest.map(|(d, _)| ((nearest[0].0 - d) / (2. * self.blend.powi(2))).exp());
        let sum = weights.iter().sum::<f64>();
        // Split the pair's existing influence across the joint plane. The
        // combined weight relative to the torso or the other leg is unchanged.
        for (i, &(distance, id)) in nearest.iter().enumerate() {
            let child = &self.bones[id as usize];
            let (Some(width), Some(parent)) = (child.bend, child.parent) else {
                continue;
            };
            if !distance.is_finite() {
                continue;
            }
            if let Some(j) = nearest
                .iter()
                .position(|&(d, k)| d.is_finite() && k as usize == parent)
            {
                let axis = sub(child.end, self.bones[parent].start);
                let length = dot(axis, axis).sqrt();
                if length == 0. {
                    continue;
                }
                let offset = dot(sub(point, child.start), axis) / length;
                let t = (0.5 + offset / (2. * width)).clamp(0., 1.);
                let pair = weights[i] + weights[j];
                weights[i] = pair * (t * t * (3. - 2. * t)).min(1.);
                weights[j] = pair - weights[i];
            }
        }
        std::array::from_fn(|i| (nearest[i].1, (weights[i] / sum) as f32))
    }

    pub fn bind(&self, source: &[u8]) -> Check<Vec<u8>> {
        self.bind_with_samples(source, |_, p| p)
    }

    pub(super) fn bind_with_samples(
        &self,
        source: &[u8],
        sample: impl Fn(usize, [f32; 3]) -> [f32; 3],
    ) -> Check<Vec<u8>> {
        if crate::checksum(source) != self.source {
            return Err("Rig source checksum mismatch");
        }
        let mesh = supported_mesh(source)?;
        let mut doc = mesh.doc;
        let count = mesh.points.len();
        self.validate(&mesh.points)?;
        let mut bin = mesh.bin.to_vec();
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut ids = Vec::with_capacity(count * 4);
        let mut weights = Vec::with_capacity(count * 16);
        for (i, p) in mesh.points.into_iter().enumerate() {
            for (id, w) in self.influences(sample(i, p).map(f64::from)) {
                ids.push(id);
                weights.extend(w.to_le_bytes());
            }
        }
        let mut matrices = Vec::new();
        let nodes = doc["nodes"].as_array_mut().unwrap();
        nodes[0]["skin"] = json!(0);
        for (i, b) in self.bones.iter().enumerate() {
            let local = sub(b.start, b.parent.map_or([0.; 3], |p| self.bones[p].start));
            let children: Vec<_> = self
                .bones
                .iter()
                .enumerate()
                .filter_map(|(j, c)| (c.parent == Some(i)).then_some(j + 1))
                .collect();
            let mut node = json!({"name":b.name,"translation":local});
            if !children.is_empty() {
                node["children"] = json!(children);
            }
            nodes.push(node);
            // Rest transforms are translations only, in column-major glTF order.
            let [x, y, z] = b.start;
            for v in [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., -x, -y, -z, 1.,
            ] {
                matrices.extend((v as f32).to_le_bytes());
            }
        }
        doc["scenes"][0]["nodes"] = json!([0, 1]);
        let joints = append(&mut doc, &mut bin, ids, count, 5121, "VEC4");
        let influences = append(&mut doc, &mut bin, weights, count, 5126, "VEC4");
        let n = self.bones.len();
        let inverse = append(&mut doc, &mut bin, matrices, n, 5126, "MAT4");
        let attrs = &mut doc["meshes"][0]["primitives"][0]["attributes"];
        attrs["JOINTS_0"] = json!(joints);
        attrs["WEIGHTS_0"] = json!(influences);
        doc["skins"] = json!([{"skeleton":1,"joints":(1..=n).collect::<Vec<_>>(),"inverseBindMatrices":inverse}]);
        cleanup::encode(doc, bin)
    }
}

fn supported_mesh(source: &[u8]) -> Check<super::Analysis<'_>> {
    let mesh = read(source)?;
    let doc = &mesh.doc;
    if !cleanup::supported(doc, mesh.bin, mesh.points.len(), mesh.faces.len() * 3)
        || doc.get("skins").is_some()
        || doc["buffers"][0].get("uri").is_some()
        || mesh
            .report
            .quality
            .as_ref()
            .is_some_and(|q| q.texture_issue.is_some())
    {
        return Err("Use an unrigged Studio or Skeuos mesh with valid embedded data");
    }
    Ok(mesh)
}

fn append(
    doc: &mut Value,
    bin: &mut Vec<u8>,
    data: Vec<u8>,
    count: usize,
    component: u32,
    kind: &str,
) -> usize {
    let views = doc["bufferViews"].as_array_mut().unwrap();
    let view = views.len();
    views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":data.len()}));
    bin.extend(data);
    let accessors = doc["accessors"].as_array_mut().unwrap();
    let id = accessors.len();
    accessors.push(json!({"bufferView":view,"componentType":component,"type":kind,"count":count}));
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Rig, Vec<u8>) {
        let bytes = crate::Mesh {
            positions: vec![[-1., 0., 0.], [0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            triangles: vec![[0, 1, 3], [1, 2, 3]],
        }
        .glb();
        let rig = Rig {
            source: crate::checksum(&bytes),
            blend: 0.05,
            bones: vec![
                Bone {
                    name: "arm".into(),
                    bend: None,
                    parent: None,
                    start: [-1., 0., 0.],
                    end: [0.; 3],
                },
                Bone {
                    name: "hand".into(),
                    bend: None,
                    parent: Some(0),
                    start: [0.; 3],
                    end: [1., 0., 0.],
                },
            ],
        };
        (rig, bytes)
    }

    #[test]
    fn bind_and_reopen() {
        let (rig, bytes) = fixture();
        assert_eq!(
            rig.influences([0.; 3]),
            [(0, 0.5), (1, 0.5), (0, 0.), (0, 0.)]
        );
        assert_eq!(rig.influences([1., 0., 0.])[0], (1, 1.));
        let output = rig.bind(&bytes).unwrap();
        assert_eq!(output, rig.bind(&bytes).unwrap());
        let mesh = read(&output).unwrap();
        let original = read(&bytes).unwrap();
        assert_eq!(mesh.faces, original.faces);
        assert_eq!(mesh.points, original.points);
        assert!(mesh.bin.starts_with(original.bin));
        assert_eq!(mesh.doc["nodes"][2]["translation"], json!([1., 0., 0.]));
        assert_eq!(mesh.doc["skins"][0]["joints"], json!([1, 2]));
        assert!(mesh.report.quality.unwrap().cleanup_blocked.is_some());
    }

    #[test]
    fn bend_blends_at_the_shared_pivot_and_requires_a_valid_parent() {
        let (mut rig, bytes) = fixture();
        rig.bones[1].bend = Some(0.25);
        assert!(rig.bind(&bytes).is_ok());
        let child_weight = |x| {
            rig.influences([x, 0., 0.])
                .into_iter()
                .find(|p| p.0 == 1)
                .unwrap()
                .1
        };
        assert_eq!(child_weight(-0.25), 0.);
        assert_eq!(child_weight(0.), 0.5);
        assert_eq!(child_weight(0.125), 0.84375);
        assert_eq!(child_weight(0.25), 1.);
        rig.bones[1].start[0] = 0.1;
        assert!(rig.bind(&bytes).is_err());
        rig.bones[1].start[0] = 0.;
        rig.bones[0].bend = Some(0.1);
        assert!(rig.bind(&bytes).is_err());
    }

    #[test]
    fn reject_stale_source_and_invalid_bones() {
        let (mut rig, bytes) = fixture();
        assert!(rig.bind(&[]).is_err());
        rig.bones[1].parent = Some(1);
        assert!(rig.bind(&bytes).is_err());
        rig.bones[1].parent = Some(0);
        rig.bones[1].end = [2., 0., 0.];
        assert!(rig.bind(&bytes).is_err());
        rig.bones[1].end = [0.; 3];
        assert!(rig.bind(&bytes).is_err());
        rig.bones[1].end = [1., 0., 0.];
        rig.blend = 0.;
        assert!(rig.bind(&bytes).is_err());
    }
}
