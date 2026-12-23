//! Read-only Phase 9.3 fixture benchmark. Reuse the editor's z-buffer and seam normals.
use super::*;
use serde_json::json;
use std::{collections::HashSet, fs, path::PathBuf};

fn face_frame() -> Frame {
    Frame {
        center: [0., 0.79, 0.],
        span: 0.30 * 0.91,
    }
}

fn render(src: &Analysis, angle: f64, out: &std::path::Path) -> Check<()> {
    let frame = face_frame();
    let (s, c) = angle.to_radians().sin_cos();
    let points: Vec<_> = src
        .points
        .iter()
        .map(|&[x, y, z]| {
            let (x, z) = (x as f64, z as f64);
            [(x * c - z * s) as f32, y, (x * s + z * c) as f32]
        })
        .collect();
    let hits = raster(src, &points, &frame, Camera::Front, None)?;
    let mut texels = vec![None; hits.len()];
    let [clay, wire, color] = face::shade(src, &points, &hits, |k, uv| texels[k] = Some(uv))?;
    for (name, img) in [("clay", clay), ("wire", wire), ("color", color)] {
        img.save(out.join(format!("{angle}-{name}.png"))).unwrap();
    }
    if angle == 0. {
        let mut stats = vec![];

        // Fixed image-space windows, independent of mesh resolution.
        for (label, rect) in WINDOWS {
            let [x, y, w, h] = rect;
            let mut faces = HashSet::new();
            let mut uv = HashSet::new();
            let mut columns = vec![HashSet::new(); w];
            let mut peak = (f64::NEG_INFINITY, 0, 0);
            for row in y..y + h {
                for col in x..x + w {
                    let k = row * SIZE + col;
                    if let Some(p) = texels[k] {
                        faces.insert(hits[k].face);
                        columns[col - x].insert(hits[k].face);
                        if hits[k].depth > peak.0 {
                            peak = (hits[k].depth, col, row);
                        }
                        uv.insert(p);
                    }
                }
            }
            let mut crossings: Vec<_> = columns.iter().map(HashSet::len).collect();
            crossings.sort_unstable();
            assert!(crossings[0] > 0);
            stats.push(json!({
                "label":label,"rect":rect,"triangles":faces.len(),"texels":uv.len(),
                "vertical":(crossings[(w-1)/2]+crossings[w/2]) as f64/2.,
                "peak":[peak.1,peak.2]
            }));
        }
        fs::write(
            out.join("stats.json"),
            serde_json::to_vec_pretty(&stats).unwrap(),
        )
        .unwrap();
    }
    Ok(())
}

#[test]
#[ignore = "requires the local Phase 5 Ultra character"]
fn face_study_subdivision_control() {
    let bytes = fs::read("../output/Skeuos-Phase5/examples/ultra.glb").unwrap();
    let checksum = crate::checksum(&bytes);
    assert_eq!(checksum, "8c2adb0c-4568096");
    let recipe: crate::Recipe = serde_json::from_value(json!({
        "kind":"mesh.v1", "source":checksum, "edits":[{"op":"subdivide","levels":1}]
    }))
    .unwrap();
    let edited = recipe.preview(Some(&bytes)).unwrap();
    let original = read(&bytes).unwrap();
    let divided = read(&edited.bytes).unwrap();
    assert_eq!(divided.faces.len(), 4 * original.faces.len());
    let depths = |m: &Analysis| raster(m, &m.points, &face_frame(), Camera::Front, None).unwrap();
    let before = depths(&original);
    let after = depths(&divided);
    let mut delta = 0.0_f64;
    let mut count = 0;
    for (_, [x, y, w, h]) in WINDOWS {
        for row in y..y + h {
            for col in x..x + w {
                let k = row * SIZE + col;
                assert!(before[k].depth.is_finite() && after[k].depth.is_finite());
                // The frame converts depth to the same scale as image coordinates.
                delta = delta.max((before[k].depth - after[k].depth).abs());
                count += 1;
            }
        }
    }
    println!(
        "{} -> {} triangles, {count} samples, worst depth change {delta:.8} px",
        original.faces.len(),
        divided.faces.len()
    );
    assert!(delta < 0.001);
}

const WINDOWS: [(&str, [usize; 4]); 4] = [
    ("Eye −X", [122, 155, 60, 40]),
    ("Eye +X", [232, 155, 60, 40]),
    ("Nose", [182, 192, 50, 50]),
    ("Mouth", [175, 243, 65, 32]),
];

#[test]
#[ignore = "requires the local Phase 5 character fixtures and a new output directory"]
fn face_study() {
    let root = PathBuf::from(std::env::var_os("SKEUOS_STUDY_DIR").unwrap());
    fs::create_dir(&root).unwrap();
    for (level, checksum) in [
        ("standard", "5a93a0a3-922884"),
        ("high", "3ef0c0bd-2644144"),
        ("ultra", "8c2adb0c-4568096"),
    ] {
        let path = format!("../output/Skeuos-Phase5/examples/{level}.glb");
        let bytes = fs::read(&path).unwrap();
        assert_eq!(crate::checksum(&bytes), checksum);
        let src = read(&bytes).unwrap();
        assert!(cleanup::supported(
            &src.doc,
            src.bin,
            src.points.len(),
            src.faces.len() * 3
        ));
        assert_eq!(src.doc["asset"]["generator"], "Creator3D");
        let out = root.join(level);
        fs::create_dir(&out).unwrap();
        for yaw in [0., 35., -35.] {
            render(&src, yaw, &out).unwrap();
        }
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
#[ignore = "requires the local Phase 5 Ultra character and reference"]
fn face_guides_replay() {
    let root = PathBuf::from("../output/Skeuos-Phase5/examples");
    let src = fs::read(root.join("ultra.glb")).unwrap();
    let image = fs::read(root.join("character-front-reference.png")).unwrap();
    let mut guides: face::Guides =
        serde_json::from_slice(include_bytes!("../../../../examples/ultra-face.json")).unwrap();
    let input = face::reference(&image).unwrap();
    assert_eq!(input.size, guides.size);
    let view = face::views(&src, guides.crop).unwrap();
    assert_ne!(view.color, view.clay);
    assert_eq!(view.source, guides.source);
    assert!(guides.align(&src, b"stale").is_err());
    assert!(guides.align(b"changed", &image).is_err());
    let a = guides.align(&src, &image).unwrap();
    assert!((a.rms - 1.2994).abs() < 0.001);
    for hit in a.anchors.iter().chain(&a.checks).flatten() {
        assert!((hit.barycentric.iter().sum::<f64>() - 1.).abs() < 1e-9);
        assert!(hit.position.into_iter().all(|v| v.is_finite()));
    }
    guides.checks[0].as_mut().unwrap().reference[0] += 10.;
    let b = guides.align(&src, &image).unwrap();
    assert_eq!(a.matrix, b.matrix);
    assert_ne!(
        a.checks[0].as_ref().unwrap().error,
        b.checks[0].as_ref().unwrap().error
    );
    guides.checks[0].as_mut().unwrap().model = [0, 0];
    assert!(guides.align(&src, &image).is_err());
    guides.anchors[0].as_mut().unwrap().model = [384, 0];
    assert!(guides.align(&src, &image).is_err());
}

#[test]
#[ignore = "requires local Phase 5 Ultra character and reference"]
fn face_sculpt_round_trip() {
    let root = PathBuf::from("../output/Skeuos-Phase5/examples");
    let src = fs::read(root.join("ultra.glb")).unwrap();
    let image = fs::read(root.join("character-front-reference.png")).unwrap();
    let mut guides: face::Guides =
        serde_json::from_slice(include_bytes!("../../../../examples/ultra-face.json")).unwrap();
    let settings = face::Relief::default();
    let result = guides.sculpt(&src, &image, settings).unwrap();
    let before = read(&src).unwrap();
    let after = read(&result.bytes).unwrap();
    assert!(result.added > 0 && result.moved > 0);
    assert_eq!(result.added + before.points.len(), after.points.len());
    assert_eq!(before.topology.boundary, after.topology.boundary);
    let original_vertices = view(&before.doc["bufferViews"][0], before.bin).unwrap();
    let new_vertices = view(&after.doc["bufferViews"][0], after.bin).unwrap();
    let mut protected = 0;
    for (a, b) in original_vertices
        .chunks_exact(32)
        .zip(new_vertices.chunks_exact(32))
    {
        assert_eq!(&a[..8], &b[..8]);
        assert_eq!(&a[24..], &b[24..]);
        let [x, y, z]: V = std::array::from_fn(|i| {
            f32::from_le_bytes(a[i * 4..i * 4 + 4].try_into().unwrap()) as f64
        });
        if x.abs() > 0.11 || !(0.69..=0.86).contains(&y) || z < 0.04 {
            assert_eq!(a, b);
            protected += 1;
        }
    }
    assert!(protected > 74_000);
    assert_eq!(
        view(&before.doc["bufferViews"][2], before.bin).unwrap(),
        view(&after.doc["bufferViews"][2], after.bin).unwrap()
    );
    let frame = face_frame();
    let a = raster(&before, &before.points, &frame, Camera::Front, None).unwrap();
    let b = raster(&after, &after.points, &frame, Camera::Front, None).unwrap();
    for (label, [x, y, w, h]) in WINDOWS {
        let mut depths = vec![];
        for k in y..y + h {
            for j in x..x + w {
                let i = k * SIZE + j;
                depths.push(b[i].depth - a[i].depth);
            }
        }
        let lo = depths.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = depths.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        println!("{label} displacement {lo:.3} to {hi:.3} crop pixels");
        assert!(hi - lo > 1.);
    }
    guides.checks = [None; 4];
    assert!(guides.sculpt(&src, &image, settings).unwrap().bytes == result.bytes);
    guides.anchors[0] = None;
    assert!(guides.sculpt(&src, &image, settings).is_err());
}

#[test]
#[ignore = "requires the local Phase 5 Ultra character"]
fn expression_round_trip() {
    let root = PathBuf::from("../output/Skeuos-Phase5/examples");
    let src = fs::read(root.join("ultra.glb")).unwrap();
    let image = fs::read(root.join("character-front-reference.png")).unwrap();
    let guides: face::Guides =
        serde_json::from_slice(include_bytes!("../../../../examples/ultra-face.json")).unwrap();
    let result = guides
        .expression_rig(&src, &image, face::Relief::default())
        .unwrap();
    assert!(crate::Rig::fit(&result).is_err());
    let model = read(&result).unwrap();
    assert!(
        model
            .report
            .quality
            .as_ref()
            .unwrap()
            .texture_issue
            .is_none()
    );
    let mesh = &model.doc["meshes"][0];
    assert_eq!(mesh["weights"], json!(vec![0.; 15]));
    let targets = mesh["primitives"][0]["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 15);
    assert_eq!(model.doc["animations"][0]["name"], "Speech");
    let mut deltas = vec![];
    for target in targets {
        let mut delta = vec![[0f32; 3]; model.points.len()];
        for key in ["POSITION", "NORMAL"] {
            let accessor = &model.doc["accessors"][target[key].as_u64().unwrap() as usize];
            let sparse = &accessor["sparse"];
            let buffer = |name: &str| {
                view(
                    &model.doc["bufferViews"]
                        [sparse[name]["bufferView"].as_u64().unwrap() as usize],
                    model.bin,
                )
                .unwrap()
            };
            let ids = buffer("indices");
            let values = buffer("values");
            assert!(ids.len() > 120 && values.len() == ids.len() * 3);
            for (index, d) in ids.chunks_exact(4).zip(values.chunks_exact(12)) {
                let id = u32::from_le_bytes(index.try_into().unwrap()) as usize;
                let v: [f32; 3] = std::array::from_fn(|k| {
                    f32::from_le_bytes(d[4 * k..4 * k + 4].try_into().unwrap())
                });
                assert!(v.iter().all(|x| x.is_finite()));
                if key == "POSITION" {
                    assert!(model.points[id][1] > 0.68);
                    delta[id] = v;
                }
            }
        }
        deltas.push(delta);
    }
    let dir = std::env::var_os("SKEUOS_EXPRESSION_DIR").map(PathBuf::from);
    if let Some(dir) = &dir {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("expression.glb"), &result).unwrap();
        face::turntable::review(&read(&src).unwrap(), &model, &guides, dir);
    }
    let frame = face_frame();
    for (name, weights) in [
        ("rest", [0., 0., 0., 0., 0.]),
        ("partial", [0.5, 0.5, 0., 0., 0.5]),
        ("closed", [1., 1., 0., 0., 0.]),
        ("open", [0., 0., 0., 0., 1.]),
        ("smile", [0., 0., 0., 1., 0.]),
        ("combined", [1., 0., 1., 1., 1.]),
    ] {
        let mut points = model.points.clone();
        for (delta, w) in deltas.iter().zip(weights) {
            for (p, d) in points.iter_mut().zip(delta) {
                for i in 0..3 {
                    p[i] += w * d[i];
                }
            }
        }
        for &tri in &model.faces {
            assert!(
                len(normal(&points, tri)) >= 0.01 * len(normal(&model.points, tri)),
                "{name} {tri:?}"
            );
        }
        let hits = raster(&model, &points, &frame, Camera::Front, None).unwrap();
        let panels: [[usize; 2]; 3] =
            serde_json::from_value(mesh["extras"]["facePanelTriangles"].clone()).unwrap();
        let visible =
            panels.map(|[lo, hi]| hits.iter().filter(|h| (lo..hi).contains(&h.face)).count());
        let oral = hits
            .iter()
            .filter(|h| h.face != usize::MAX && h.face >= panels[2][1])
            .count();
        println!("{name} visible eyes and lining {visible:?}, teeth and tongue {oral}");
        for i in 0..2 {
            let [lo, hi] = panels[i];
            for &id in model.faces[lo..hi].iter().flatten() {
                assert_eq!(deltas[i][id as usize], [0.; 3]);
            }
            match weights[i] {
                0. => assert!(visible[i] > 450),
                1. => assert_eq!(visible[i], 0),
                _ => assert!((100..450).contains(&visible[i])),
            }
        }
        if weights[4] == 0. {
            assert_eq!(visible[2], 0);
            assert_eq!(oral, 0);
        } else {
            assert!(visible[2] + oral > 100 && oral > 30);
        }
        if let Some(dir) = &dir {
            let [clay, _, color] = face::shade(&model, &points, &hits, |_, _| {}).unwrap();
            for (layer, img) in [("clay", clay), ("color", color)] {
                img.save(dir.join(format!("{name}-{layer}.png"))).unwrap();
            }
        }
    }
}
