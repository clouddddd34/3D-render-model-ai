use serde_json::{Value, json};
use skeuos::{Mesh, MeshReport, inspect_glb, keep_largest};

// Two adjacent triangles share XYZ but use different UVs. A third is isolated.
fn fixture() -> (Value, Vec<u8>) {
    let mut bin = Vec::new();
    for (i, [x, y]) in [
        [0f32, 0.],
        [1., 0.],
        [0., 1.],
        [-0., 1.],
        [1., 0.],
        [1., 1.],
        [4., 0.],
        [5., 0.],
        [4., 1.],
    ]
    .into_iter()
    .enumerate()
    {
        for v in [x, y, 0., 0., 0., 1., i as f32 / 10., y] {
            bin.extend(v.to_le_bytes());
        }
    }
    for i in 0..9u32 {
        bin.extend(i.to_le_bytes());
    }
    // Only a header is needed for the structural image check.
    bin.extend(b"\x89PNG\r\n\x1a\n");
    let doc = json!({
        "asset":{"version":"2.0","generator":"Creator3D"},
        "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},"indices":3,"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
        "textures":[{"source":0}],"images":[{"bufferView":2,"mimeType":"image/png"}],
        "buffers":[{"byteLength":bin.len()}],
        "bufferViews":[{"buffer":0,"byteLength":288,"byteStride":32},{"buffer":0,"byteOffset":288,"byteLength":36},{"buffer":0,"byteOffset":324,"byteLength":8}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":9,"type":"VEC3"},
                     {"bufferView":0,"componentType":5126,"count":9,"type":"VEC3","byteOffset":12},
                     {"bufferView":0,"componentType":5126,"count":9,"type":"VEC2","byteOffset":24},
                     {"bufferView":1,"componentType":5125,"count":9,"type":"SCALAR"}]
    });
    (doc, bin)
}
fn encode(doc: &Value, bin: &[u8]) -> Vec<u8> {
    let mut header = serde_json::to_vec(doc).unwrap();
    header.resize(header.len().next_multiple_of(4), b' ');
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(((28 + header.len() + bin.len()) as u32).to_le_bytes());
    for (kind, data) in [(b"JSON", header.as_slice()), (b"BIN\0", bin)] {
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(kind);
        bytes.extend(data);
    }
    bytes
}
#[test]
fn seam_preserved_and_preview_deterministic() {
    let (doc, bin) = fixture();
    let original = encode(&doc, &bin);
    let before = inspect_glb(&original).unwrap().quality.unwrap();
    assert_eq!(
        (
            before.components,
            before.boundary_edges,
            before.removable_triangles
        ),
        (2, 7, 1)
    );
    let (copy, removed) = keep_largest(&original).unwrap();
    assert_eq!(original, encode(&doc, &bin));
    assert_eq!(removed, 1);
    assert_eq!(copy, keep_largest(&original).unwrap().0);
    let report = inspect_glb(&copy).unwrap();
    assert_eq!((report.vertices, report.triangles), (6, 2));
    let q = report.quality.unwrap();
    assert_eq!(
        (q.components, q.boundary_edges, q.winding_conflicts),
        (1, 4, 0)
    );
    let start = 28 + u32::from_le_bytes(copy[12..16].try_into().unwrap()) as usize;
    assert_eq!(&copy[start..start + 192], &bin[..192]);
    assert_eq!(&copy[start + 216..], &bin[324..]);
    assert!(keep_largest(&copy).is_err());
}
#[test]
fn invalid_uv_and_texture_block_cleanup() {
    let (mut doc, mut bin) = fixture();
    doc["textures"][0]["source"] = json!(12);
    let glb = encode(&doc, &bin);
    assert!(
        inspect_glb(&glb)
            .unwrap()
            .quality
            .unwrap()
            .texture_issue
            .is_some()
    );
    assert!(keep_largest(&glb).is_err());
    doc["textures"][0]["source"] = json!(0);
    bin[24..28].copy_from_slice(&f32::NAN.to_le_bytes());
    let glb = encode(&doc, &bin);
    assert_eq!(
        inspect_glb(&glb)
            .unwrap()
            .quality
            .unwrap()
            .texture_issue
            .as_deref(),
        Some("Non-finite UV coordinates")
    );
    assert!(keep_largest(&glb).is_err());
}
#[test]
fn unsupported_edits_and_invalid_ranges() {
    let (mut doc, bin) = fixture();
    doc["nodes"][0]["translation"] = json!([0, 1, 2]);
    let glb = encode(&doc, &bin);
    assert!(
        inspect_glb(&glb)
            .unwrap()
            .quality
            .unwrap()
            .cleanup_blocked
            .is_some()
    );
    assert!(keep_largest(&glb).is_err());
    doc["accessors"][0]["byteOffset"] = json!(u64::MAX);
    assert!(inspect_glb(&encode(&doc, &bin)).is_err());
    doc["accessors"][0]["byteOffset"] = json!(0);
    doc["accessors"][3]["count"] = json!(u64::MAX);
    assert!(inspect_glb(&encode(&doc, &bin)).is_err());
}
#[test]
fn inspect_small_index_types() {
    for (component, width) in [(5121, 1), (5123, 2)] {
        let (mut doc, mut bin) = fixture();
        doc["accessors"][3]["componentType"] = json!(component);
        for i in 0..9 {
            bin[288 + i * width..288 + (i + 1) * width]
                .copy_from_slice(&(i as u32).to_le_bytes()[..width]);
        }
        let glb = encode(&doc, &bin);
        let q = inspect_glb(&glb).unwrap().quality.unwrap();
        assert_eq!((q.components, q.boundary_edges), (2, 7));
        assert!(keep_largest(&glb).is_err());
    }
}
#[test]
fn procedural_copy_and_legacy_metadata() {
    let old: MeshReport =
        serde_json::from_str(r#"{"vertices":3,"triangles":1,"degenerateTriangles":0}"#).unwrap();
    assert!(old.quality.is_none());
    let m = Mesh {
        positions: vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [2., 0., 0.],
            [3., 0., 0.],
            [2., 1., 0.],
        ],
        triangles: vec![[0, 1, 2], [3, 4, 5]],
    };
    let (copy, n) = keep_largest(&m.glb()).unwrap();
    let r = inspect_glb(&copy).unwrap();
    assert_eq!((r.vertices, r.triangles, n), (3, 1, 1));
    assert!(!r.quality.unwrap().texture_present);
}

#[test]
fn textured_cap_keeps_old_vertex_bytes_and_embedded_image() {
    let (mut doc, mut bin) = fixture();
    let mut vertices = Vec::new();
    for [x, y, z] in [
        [0f32, 0., 0.],
        [1., 0., 0.],
        [1., 1., 0.],
        [0., 1., 0.],
        [0.5, 0.5, 30.],
    ] {
        for v in [x, y, z, 0., 0., -1., x, y] {
            vertices.extend(v.to_le_bytes());
        }
    }
    let image = bin.split_off(324);
    bin = vertices.clone();
    for i in [0u32, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4] {
        bin.extend(i.to_le_bytes());
    }
    bin.extend(&image);
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    doc["bufferViews"][0]["byteLength"] = json!(160);
    doc["bufferViews"][1]["byteOffset"] = json!(160);
    doc["bufferViews"][1]["byteLength"] = json!(48);
    doc["bufferViews"][2]["byteOffset"] = json!(208);
    for i in 0..3 {
        doc["accessors"][i]["count"] = json!(5);
    }
    doc["accessors"][3]["count"] = json!(12);
    let options = skeuos::RepairOptions {
        fill_holes: true,
        split_edges: true,
    };
    let copy = skeuos::repair_glb(&encode(&doc, &bin), options).unwrap();
    let start = 28 + u32::from_le_bytes(copy[12..16].try_into().unwrap()) as usize;
    assert_eq!(&copy[start..start + 160], &vertices);
    assert_eq!(&copy[start + 184..start + 188], &0.5f32.to_le_bytes());
    assert_eq!(&copy[start + 188..start + 192], &0.5f32.to_le_bytes());
    assert!(copy.ends_with(&image));
    let q = inspect_glb(&copy).unwrap().quality.unwrap();
    assert!(q.texture_present && q.texture_issue.is_none());
    assert_eq!(q.boundary_edges, 0);
    doc["images"][0]["bufferView"] = json!(99);
    assert!(skeuos::repair_glb(&encode(&doc, &bin), options).is_err());
}

#[test]
fn refinement_preserves_faces_and_blocks_repeated_estimation() {
    let (doc, bin) = fixture();
    let original = encode(&doc, &bin);
    let mut image = image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 0, 0, 0]));
    for y in 2..30 {
        for x in 3..29 {
            image.put_pixel(x, y, image::Rgba([180, 30, 55, 255]));
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let opts = skeuos::RefineOptions {
        texture: true,
        surface: false,
    };
    let copy = skeuos::refine_glb(&original, opts, Some(png.get_ref())).unwrap();
    let report = inspect_glb(&copy).unwrap();
    let q = report.quality.unwrap();
    assert!(q.refined_texture && q.texture_present);
    assert_eq!(
        (report.triangles, q.components, q.boundary_edges),
        (3, 2, 7)
    );
    assert!(skeuos::refine_glb(&copy, opts, None).is_err());
    assert!(skeuos::refine_glb(&original, opts, Some(b"broken")).is_err());
    assert!(keep_largest(&copy).is_ok());
    assert_eq!(original, encode(&doc, &bin));
}

#[test]
fn smooth_closed_procedural_part_preserves_topology() {
    let part: skeuos::Part = serde_json::from_str(include_str!("../examples/collar.json")).unwrap();
    let input = part.build().unwrap().glb();
    let opts = skeuos::RefineOptions {
        texture: false,
        surface: true,
    };
    let result = skeuos::refine_glb(&input, opts, None).unwrap();
    let report = inspect_glb(&result).unwrap();
    let q = report.quality.unwrap();
    assert_eq!(
        (
            report.triangles,
            q.boundary_edges,
            q.non_manifold_edges,
            q.components
        ),
        (2112, 0, 0, 1)
    );
    assert_ne!(input, result);
    assert!(
        skeuos::refine_glb(
            &input,
            skeuos::RefineOptions {
                texture: true,
                surface: false
            },
            None
        )
        .is_err()
    );
}
