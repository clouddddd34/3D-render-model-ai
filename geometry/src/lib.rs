mod inspect;
pub use inspect::Rig;
pub use inspect::face;
mod iteration;
mod modeling;
pub use iteration::{Iteration, IterationPlan, IterationReport};
pub use modeling::{MeshEdit, ModelPreview, Pick, Recipe, checksum};
mod matte;
pub use inspect::{
    Brush, Camera, Operation, RefineOptions, Review, SharedReference, ViewAngle, refine_glb,
    refine_with_view, refine_with_views, review,
};
mod topology;
pub use inspect::{
    Defects, Generation, MeshReport, Quality, RepairOptions, inspect_embedded_glb, inspect_glb,
    keep_largest, repair_glb,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    segments: usize,
    sections_mm: Vec<Section>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    height: f64,
    outer_radius: f64,
    inner_radius: f64,
}

pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl Part {
    pub fn build(&self) -> Result<Mesh, &'static str> {
        let n = self.segments;
        let levels = &self.sections_mm;
        if !(8..=512).contains(&n) || !(2..=128).contains(&levels.len()) {
            return Err("Expected 8 to 512 segments and 2 to 128 sections");
        }
        for s in levels {
            if !(0.0..=10000.0).contains(&s.height)
                || !(0.01..=10000.0).contains(&s.inner_radius)
                || !(s.inner_radius + 0.01..=10000.0).contains(&s.outer_radius)
            {
                return Err("Invalid section. Minimum bore radius and wall are 0.01 mm");
            }
        }
        // A horizontal shoulder must be internal, with one continuous bore.
        let mut profile = Vec::new();
        for (i, s) in levels.iter().enumerate() {
            if i > 0 {
                let prev = &levels[i - 1];
                if s.height == prev.height {
                    if i == 1
                        || i + 1 == levels.len()
                        || levels[i - 2].height == s.height
                        || s.inner_radius != prev.inner_radius
                        || (s.outer_radius - prev.outer_radius).abs() < 0.01
                    {
                        return Err("Invalid shoulder");
                    }
                } else if s.height - prev.height < 0.01 {
                    return Err("Sections must ascend by at least 0.01 mm");
                }
            }
            profile.push((s.outer_radius, s.height));
        }
        for s in levels.iter().rev() {
            if profile.last() != Some(&(s.inner_radius, s.height)) {
                profile.push((s.inner_radius, s.height));
            }
        }
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        for (row, &(radius, y)) in profile.iter().enumerate() {
            for i in 0..n {
                let (sin, cos) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
                positions.push([radius * cos, y, radius * sin].map(|v| (v / 1000.) as f32));
                let index = |r: usize, j: usize| ((r % profile.len()) * n + j % n) as u32;
                let a = index(row, i);
                let b = index(row + 1, i);
                let c = index(row + 1, i + 1);
                let d = index(row, i + 1);
                triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
        Ok(Mesh {
            positions,
            triangles,
        })
    }
}

impl Mesh {
    pub fn glb(&self) -> Vec<u8> {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut bin = Vec::new();
        for p in &self.positions {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
                bin.extend(p[k].to_le_bytes());
            }
        }
        let offset = bin.len();
        for i in self.triangles.iter().flatten() {
            bin.extend(i.to_le_bytes());
        }
        let doc = json!({
            "asset":{"version":"2.0","generator":"Skeuos"},
            "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
            "buffers":[{"byteLength":bin.len()}],
            "bufferViews":[{"buffer":0,"byteLength":offset,"target":34962},
                {"buffer":0,"byteOffset":offset,"byteLength":bin.len()-offset,"target":34963}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":self.positions.len(),"type":"VEC3","min":min,"max":max},
                {"bufferView":1,"componentType":5125,"count":self.triangles.len()*3,"type":"SCALAR"}]
        });
        pack_glb(doc, bin)
    }
}

fn pack_glb(document: serde_json::Value, bin: Vec<u8>) -> Vec<u8> {
    let mut doc = document.to_string().into_bytes();
    while doc.len() % 4 != 0 {
        doc.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(((28 + doc.len() + bin.len()) as u32).to_le_bytes());
    for (kind, data) in [(b"JSON", doc), (b"BIN\0", bin)] {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(kind);
        out.extend(data);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Part {
        serde_json::from_str(include_str!("../examples/collar.json")).unwrap()
    }
    #[test]
    fn closed_and_outward() {
        let mesh = example().build().unwrap();
        let mut edges = std::collections::HashSet::new();
        let mut volume = 0.;
        for &[a, b, c] in &mesh.triangles {
            for pair in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(pair));
            }
            let [x, y, z] = [a, b, c].map(|i| mesh.positions[i as usize].map(f64::from));
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ]
            };
            let delta = |v: [f64; 3]| std::array::from_fn(|k| v[k] - x[k]);
            assert_ne!(cross(delta(y), delta(z)), [0.; 3]);
            volume += cross(y, z).iter().zip(x).map(|(p, q)| p * q).sum::<f64>() / 6.;
        }
        assert!(volume > 0.);
        assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
        assert_eq!(mesh.glb(), example().build().unwrap().glb());
    }
    #[test]
    fn rejects_invalid_shapes() {
        let mut p = example();
        p.sections_mm[2].height = 1.;
        assert!(p.build().is_err());
        let mut p = example();
        p.sections_mm[0].inner_radius = 25.;
        assert!(p.build().is_err());
        let mut p = example();
        p.segments = 0;
        assert!(p.build().is_err());
    }
}
