//! The Studio inspection mesh is flat. Export a second GLB with named nodes
//! and local geometry so tools can select and transform individual instances.
use super::*;
use serde_json::{Value, json};

pub(super) fn color(i: usize) -> [u8; 3] {
    const COLORS: [[u8; 3]; 6] = [
        [164, 199, 240],
        [255, 179, 100],
        [89, 225, 201],
        [197, 168, 248],
        [249, 143, 151],
        [229, 221, 177],
    ];
    COLORS[i % COLORS.len()]
}

pub(super) fn encode(items: &[Instance]) -> Check<Vec<u8>> {
    let mut nodes = Vec::<Value>::new();
    let mut indices = BTreeMap::<Vec<String>, usize>::new();
    let (mut meshes, mut views, mut accessors, mut materials) = (vec![], vec![], vec![], vec![]);
    let mut bin = vec![];
    for (i, item) in items.iter().enumerate() {
        let mut parent: Option<usize> = None;
        for depth in 1..=item.path.len() {
            let key = &item.path[..depth];
            let index = *indices.entry(key.to_vec()).or_insert_with(|| {
                let index = nodes.len();
                nodes.push(json!({"name":key.last()}));
                if let Some(p) = parent {
                    if nodes[p]["children"].is_null() {
                        nodes[p]["children"] = json!([]);
                    }
                    nodes[p]["children"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!(index));
                }
                index
            });
            parent = Some(index);
        }
        let leaf = &mut nodes[parent.unwrap()];
        leaf["mesh"] = json!(i);
        let [a, b, c] = item.rotation.to_cols_array_2d();
        let p = item.position / 1000.;
        leaf["matrix"] = json!([
            a[0], a[1], a[2], 0, b[0], b[1], b[2], 0, c[0], c[1], c[2], 0, p.x, p.y, p.z, 1
        ]);
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let offset = bin.len();
        for point in &item.solid.points {
            for (k, value) in (*point / 1000.)
                .as_vec3()
                .to_array()
                .into_iter()
                .enumerate()
            {
                low[k] = low[k].min(value);
                high[k] = high[k].max(value);
                bin.extend(value.to_le_bytes());
            }
        }
        let start = bin.len();
        views
            .push(json!({"buffer":0,"byteOffset":offset,"byteLength":start-offset,"target":34962}));
        for v in item.solid.faces.iter().flatten() {
            bin.extend(v.to_le_bytes());
        }
        views.push(
            json!({"buffer":0,"byteOffset":start,"byteLength":bin.len()-start,"target":34963}),
        );
        accessors.push(json!({"bufferView":i*2,"count":item.solid.points.len(),"componentType":5126,"type":"VEC3","min":low,"max":high}));
        accessors.push(json!({"bufferView":i*2+1,"count":item.solid.faces.len()*3,"componentType":5125,"type":"SCALAR"}));
        let [r, g, b] = color(i).map(|v| (v as f64 / 255.).powf(2.2));
        materials.push(json!({"pbrMetallicRoughness":{"baseColorFactor":[r,g,b,1],"metallicFactor":0.15,"roughnessFactor":0.62}}));
        meshes.push(json!({"name":item.path.last(),"primitives":[{"attributes":{"POSITION":i*2},"indices":i*2+1,"material":i}]}));
    }
    Ok(crate::pack_glb(
        json!({
            "asset":{"version":"2.0","generator":"Skeuos"},"scene":0,"scenes":[{"nodes":[0]}],
            "nodes":nodes,"meshes":meshes,"materials":materials,"accessors":accessors,
            "bufferViews":views,"buffers":[{"byteLength":bin.len()}]
        }),
        bin,
    ))
}
