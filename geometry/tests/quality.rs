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
fn studio_requires_embedded_resources_even_when_geometry_is_readable() {
    let (doc, bin) = fixture();
    assert!(skeuos::inspect_embedded_glb(&encode(&doc, &bin)).is_ok());
    for key in ["images", "buffers"] {
        let mut linked = doc.clone();
        linked[key][0]["uri"] = json!("external.bin");
        let bytes = encode(&linked, &bin);
        assert!(inspect_glb(&bytes).is_ok());
        assert!(skeuos::inspect_embedded_glb(&bytes).is_err());
    }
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

// A closed box with a distinct face for each camera direction.
fn box_glb() -> Vec<u8> {
    let (mut doc, _) = fixture();
    let mut bin = Vec::new();
    for z in [-1f32, 1.] {
        for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            for v in [x, y, z, 0., 0., 1., 0., 0.] {
                bin.extend(v.to_le_bytes());
            }
        }
    }
    for [a, b, c, d] in [
        [4u32, 5, 6, 7],
        [1, 0, 3, 2],
        [5, 1, 2, 6],
        [0, 4, 7, 3],
        [0, 1, 5, 4],
        [7, 6, 2, 3],
    ] {
        for i in [a, b, c, a, c, d] {
            bin.extend(i.to_le_bytes());
        }
    }
    bin.extend(b"\x89PNG\r\n\x1a\n");
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    doc["bufferViews"][0]["byteLength"] = json!(256);
    doc["bufferViews"][1]["byteOffset"] = json!(256);
    doc["bufferViews"][1]["byteLength"] = json!(144);
    doc["bufferViews"][2]["byteOffset"] = json!(400);
    for i in 0..3 {
        doc["accessors"][i]["count"] = json!(8);
    }
    doc["accessors"][3]["count"] = json!(36);
    encode(&doc, &bin)
}

fn pattern(left: [u8; 3], right: [u8; 3]) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(36, 36, |x, y| {
        let [r, g, b] = if x < 18 { left } else { right };
        let a = if (2..34).contains(&x) && (2..34).contains(&y) {
            255
        } else {
            0
        };
        image::Rgba([r, g, b, a])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

fn face_color(glb: &[u8], face: usize) -> [u8; 3] {
    let end = 20 + u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&glb[20..end]).unwrap();
    let bin = &glb[end + 8..];
    let offset = |view: usize| doc["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
    let image = image::load_from_memory(&bin[offset(2)..])
        .unwrap()
        .to_rgb8();
    let word = |at: usize| bin[at..at + 4].try_into().unwrap();
    let mut uv = [0f32; 2];
    for k in 0..3 {
        let id = u32::from_le_bytes(word(offset(1) + face * 12 + k * 4)) as usize;
        for (axis, v) in uv.iter_mut().enumerate() {
            *v += f32::from_le_bytes(word(id * 32 + 24 + axis * 4)) / 3.;
        }
    }
    image
        .get_pixel(
            (uv[0] * image.width() as f32) as u32,
            (uv[1] * image.height() as f32) as u32,
        )
        .0
}

#[test]
fn extra_view_keeps_front_and_maps_asymmetric_left_and_right() {
    use skeuos::{ViewAngle::*, refine_with_view};
    let original = box_glb();
    let red = [200, 25, 10];
    let (blue, green) = ([10, 20, 230], [20, 200, 10]);
    let front = pattern(red, red);
    let extra = pattern(blue, green);
    let opts = skeuos::RefineOptions {
        texture: true,
        surface: false,
    };
    let base = skeuos::refine_glb(&original, opts, Some(&front)).unwrap();
    for (angle, face) in [(Rear, 2), (PositiveX, 4), (NegativeX, 6)] {
        let result = refine_with_view(&base, opts, None, Some((angle, &extra))).unwrap();
        let report = inspect_glb(&result).unwrap();
        let q = report.quality.unwrap();
        assert_eq!(q.additional_view, Some(angle));
        assert_eq!(
            (report.triangles, q.boundary_edges, q.non_manifold_edges),
            (12, 0, 0)
        );
        assert_eq!(face_color(&result, 0), red);
        assert_eq!(face_color(&result, face), green);
        assert_eq!(face_color(&result, face + 1), blue);
        assert!(refine_with_view(&result, opts, None, Some((angle, &extra))).is_err());
        if angle == Rear {
            let direct =
                refine_with_view(&original, opts, Some(&front), Some((angle, &extra))).unwrap();
            assert_eq!(result, direct);
            let reset = skeuos::refine_glb(&result, opts, Some(&front)).unwrap();
            assert_eq!(
                inspect_glb(&reset)
                    .unwrap()
                    .quality
                    .unwrap()
                    .additional_view,
                None
            );
        }
    }
}

#[test]
fn simultaneous_views_are_independent_of_input_order_and_keep_the_front() {
    use skeuos::{ViewAngle::*, refine_with_views};
    let input = box_glb();
    let opts = skeuos::RefineOptions {
        texture: true,
        surface: false,
    };
    let (a, b, c, d) = ([175, 40, 20], [10, 190, 55], [15, 20, 170], [200, 180, 10]);
    let front = pattern(a, a);
    let back = pattern(b, b);
    let pos = pattern(c, c);
    let neg = pattern(d, d);
    let views = [
        (Rear, back.as_slice()),
        (PositiveX, pos.as_slice()),
        (NegativeX, neg.as_slice()),
    ];
    let run =
        |views: &[(skeuos::ViewAngle, &[u8])]| refine_with_views(&input, opts, Some(&front), views);
    let result = run(&views).unwrap();
    assert_eq!(result, run(&[views[2], views[0], views[1]]).unwrap());
    for (i, color) in [a, b, c, d].into_iter().enumerate() {
        assert_eq!(face_color(&result, i * 2), color);
    }
    let q = inspect_glb(&result).unwrap().quality.unwrap();
    assert_eq!(q.additional_views, [Rear, PositiveX, NegativeX]);
    assert_eq!(
        (q.boundary_edges, q.non_manifold_edges, q.components),
        (0, 0, 1)
    );
    assert!(run(&[views[0], (Rear, &pos)]).is_err());
    assert!(run(&[views[0], (PositiveX, &back)]).is_err());
    assert!(refine_with_views(&result, opts, None, &views).is_err());
}

#[test]
fn extra_view_rejects_missing_texture_duplicate_and_empty_inputs() {
    use skeuos::{RefineOptions, ViewAngle::Rear, refine_with_view};
    let original = box_glb();
    let front = pattern([255, 0, 0], [255, 0, 0]);
    let opts = RefineOptions {
        texture: true,
        surface: false,
    };
    assert!(refine_with_view(&original, opts, Some(&front), Some((Rear, &front))).is_err());
    assert!(refine_with_view(&original, opts, Some(&front), Some((Rear, &[]))).is_err());
    let surface = RefineOptions {
        texture: false,
        surface: true,
    };
    assert!(refine_with_view(&original, surface, None, Some((Rear, &front))).is_err());
}

#[test]
fn local_edit_keeps_uv_seams_texture_and_untouched_records() {
    let original = box_glb();
    let mut doc: Value = serde_json::from_slice(
        &original[20..20 + u32::from_le_bytes(original[12..16].try_into().unwrap()) as usize],
    )
    .unwrap();
    // Duplicate the top right front corner across a UV seam.
    let mut data = original[original.len() - 408..].to_vec();
    let mut duplicate = data[192..224].to_vec();
    duplicate[24..28].copy_from_slice(&0.9f32.to_le_bytes());
    data.splice(256..256, duplicate);
    data[296..300].copy_from_slice(&8u32.to_le_bytes());
    doc["buffers"][0]["byteLength"] = json!(data.len());
    doc["bufferViews"][0]["byteLength"] = json!(288);
    doc["bufferViews"][1]["byteOffset"] = json!(288);
    doc["bufferViews"][2]["byteOffset"] = json!(432);
    for i in 0..3 {
        doc["accessors"][i]["count"] = json!(9);
    }
    let source = encode(&doc, &data);
    let brush = skeuos::Brush {
        camera: skeuos::Camera::Front,
        x: 350,
        y: 30,
        radius: 5.,
    };
    let preview =
        skeuos::review(&source, Some(brush), skeuos::Operation::Inflate, 0.5, &[]).unwrap();
    assert_eq!((preview.selected, preview.moved), (1, 1));
    let result = preview.candidate.unwrap();
    let after = &result[result.len() - data.len()..];
    assert_ne!(&after[192..204], &data[192..204]);
    assert_eq!(&after[192..204], &after[256..268]);
    assert_eq!(&after[..192], &data[..192]);
    assert_eq!(&after[216..256], &data[216..256]);
    assert_eq!(&after[280..], &data[280..]);
}

#[test]
fn subdivision_keeps_texture_and_distinct_uv_charts() {
    let (doc, bin) = fixture();
    let src = encode(&doc, &bin);
    let r:skeuos::Recipe=serde_json::from_value(json!({"kind":"mesh.v1","source":skeuos::checksum(&src),"edits":[{"op":"subdivide","levels":1}]})).unwrap();
    let p = r.preview(Some(&src)).unwrap();
    assert_eq!((p.inspection.vertices, p.inspection.triangles), (18, 12));
    let q = p.inspection.quality.unwrap();
    assert_eq!((q.components, q.boundary_edges), (2, 14));
    assert!(q.texture_present && q.texture_issue.is_none());
    assert!(p.bytes.ends_with(b"\x89PNG\r\n\x1a\n"));
}
