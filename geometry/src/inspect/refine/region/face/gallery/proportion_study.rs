//! A controlled same-topology experiment. The goal surface has an asymmetric
//! cheek and smooth analytic displacements independent of the profile solver.
use super::*;

fn rotate(points: &[[f32; 3]], yaw: f64) -> Vec<[f32; 3]> {
    let (s, c) = yaw.to_radians().sin_cos();
    points
        .iter()
        .map(|&[x, y, z]| {
            let (x, z) = (x as f64, z as f64 - 0.062);
            [(x * c - z * s) as f32, y, (x * s + z * c + 0.062) as f32]
        })
        .collect()
}

#[test]
#[ignore = "builds an original three-view character and replays the head fit"]
fn proportion_study() {
    let out = std::env::var_os("SKEUOS_HEAD_DIR").map(PathBuf::from);
    if let Some(path) = &out {
        fs::create_dir(path).unwrap();
    }
    let write = |name: &str, data: &[u8]| {
        if let Some(path) = &out {
            fs::write(path.join(name), data).unwrap()
        }
    };
    let character = Character {
        warm: false,
        width: 0.164,
        spacing: 0.136,
        eyes: 0.804,
        lips: 0.71,
    };
    let bytes = character.model();
    let src = read(&bytes).unwrap();
    let (mut guides, reference) = character.guides(&bytes, &src);
    let frame = crop_frame(&src.points, guides.crop).unwrap();
    let rest = guides
        .sculpt(&bytes, &reference, Relief::default())
        .unwrap();
    let baseline = read(&rest.bytes).unwrap();
    let mut target = baseline.points.clone();
    let d = character.spacing;
    let mut tracked = vec![];
    let mut head_vertex = vec![false; target.len()];
    for (tri, &label) in baseline.faces.iter().zip(&baseline.topology.labels) {
        if label == baseline.topology.largest {
            for &id in tri {
                head_vertex[id as usize] = true;
            }
        }
    }
    for (i, p) in target.iter_mut().enumerate() {
        let [x, y, z] = p.map(f64::from);
        let (u, v) = (x / d, (character.eyes - y) / d);
        if !head_vertex[i] || v < 0. {
            continue;
        }
        let gaussian = |x: f64, y: f64| (-x * x - y * y).exp();
        let front = ((z - 0.04) / 0.055).clamp(0., 1.);
        // Independent target, no call to the head fitting equations.
        p[0] = (x * (1. - 0.055 * gaussian((v - 0.85) / 0.34, 0.) * u.abs().min(1.))) as f32;
        p[1] = (y + 0.07 * v * d) as f32;
        p[2] = (z + d
            * front
            * (0.10 * gaussian(u / 0.21, (v - 0.41) / 0.17)
                + 0.045 * gaussian(u / 0.39, (v - 0.74) / 0.25)
                + 0.060 * gaussian(u / 0.39, (v - 0.94) / 0.16)
                + 0.025 * gaussian((u - 0.53) / 0.27, (v - 0.42) / 0.26))) as f32;
        if z > 0.095 && u.abs() < 0.62 && (0.22..1.0).contains(&v) {
            tracked.push(i);
        }
    }
    assert!(tracked.len() > 500);
    let render = |points: &[[f32; 3]], angle: f64| {
        let rotated = rotate(points, angle);
        let hits = raster(&baseline, &rotated, &frame, Camera::Front, None).unwrap();
        let [clay, _, color] = shade(&baseline, &rotated, &hits, |_, _| {}).unwrap();
        (hits, clay, color)
    };
    let (_, _, front) = render(&target, 0.);
    let image = texture::encode(&front).unwrap();
    guides.reference = checksum(&image);
    let row = |i: usize| guides.anchors[i].unwrap().point()[1];
    let eye = row(0);
    let lips = eye + 0.93 * (row(4) - eye);
    let chin = eye + 0.93 * (row(6) - eye);
    for (i, h) in [(4, lips), (5, lips), (6, chin)] {
        guides.anchors[i].as_mut().unwrap().reference[1] = h;
    }
    let (side, clay, _) = render(&target, 90.);
    let profile = Profile {
        size: [384; 2],
        facing_left: true,
        marks: [
            eye,
            eye + 0.59 * (lips - eye),
            lips,
            eye + 0.83 * (chin - eye),
        ]
        .map(|y| {
            let row = &side[y as usize * SIZE..][..SIZE];
            let x = row.iter().position(|h| h.face != usize::MAX).unwrap();
            [x as f64 + 0.5, y]
        }),
    };
    let head = Head {
        match_front: true,
        jaw_width: -0.05,
        ..Default::default()
    };
    let front_only = Relief {
        head: Some(head),
        ..Default::default()
    };
    let paired = Relief {
        head: Some(Head {
            profile: Some(profile),
            ..head
        }),
        ..front_only
    };
    let single = guides.sculpt(&bytes, &image, front_only).unwrap();
    let both = guides.sculpt(&bytes, &image, paired).unwrap();
    let single_mesh = read(&single.bytes).unwrap();
    let paired_mesh = read(&both.bytes).unwrap();
    let report = both.shape.unwrap();
    let [scale, tx, ty] = report.overlay.unwrap();
    // The model vertex passes through f32 before projecting to crop pixels.
    assert!((scale - 1.).abs() < 1e-6 && ty.abs() < 1e-4);
    let profile_png = STANDARD.decode(&both.after[3].clay).unwrap();
    let preview = texture::decode(&profile_png).unwrap();
    for [x, y] in profile.marks {
        let first = (0..SIZE as u32)
            .find(|&col| preview.get_pixel(col, y as u32).0[..3] != [26, 33, 43])
            .unwrap();
        assert!(
            (first as f64 + 0.5 - (x * scale + tx)).abs() < 2.,
            "Preview does not align at {y}"
        );
    }
    println!(
        "Side residuals {:?} -> {:?}",
        report.profile_before_px, report.profile_after_px
    );
    assert!(
        report
            .profile_after_px
            .unwrap()
            .iter()
            .all(|v| v.abs() < 1.)
    );
    for m in [&single_mesh, &paired_mesh] {
        assert_eq!(m.faces, baseline.faces);
        let attrs = |mesh: &Analysis| {
            view(&mesh.doc["bufferViews"][0], mesh.bin)
                .unwrap()
                .to_vec()
        };
        let original = attrs(&baseline);
        for (i, (a, b)) in original
            .chunks_exact(32)
            .zip(attrs(m).chunks_exact(32))
            .enumerate()
        {
            assert_eq!(&a[24..], &b[24..]);
            if !head_vertex[i] {
                assert_eq!(a, b);
            }
        }
    }
    assert!(
        paired_mesh
            .points
            .iter()
            .zip(&single_mesh.points)
            .all(|(a, b)| a[..2] == b[..2])
    );
    // Hold out the two oblique cameras. Measure corresponding projected
    // points across the central face without refitting either camera.
    let mut metrics = json!({});
    for yaw in [0., 35., -35.] {
        let expected = rotate(&target, yaw);
        let errors = [&baseline, &single_mesh, &paired_mesh].map(|mesh| {
            let predicted = rotate(&mesh.points, yaw);
            let mut distances: Vec<_> = tracked
                .iter()
                .map(|&i| {
                    let [a, b, _] = frame.pixel(predicted[i], Camera::Front);
                    let [x, y, _] = frame.pixel(expected[i], Camera::Front);
                    (x - a).hypot(y - b)
                })
                .collect();
            distances.sort_by(f64::total_cmp);
            [
                distances[distances.len() / 2],
                distances[distances.len() * 95 / 100],
            ]
        });
        println!(
            "Yaw {yaw}, {} vertices, median / p95 {errors:?}",
            tracked.len()
        );
        assert!(errors[1][0] < errors[0][0]);
        if yaw != 0. {
            assert!(errors[2][0] < errors[1][0] && errors[2][1] < errors[1][1]);
        }
        metrics[yaw.to_string()] = json!(errors);
    }
    write(
        "metrics.json",
        &serde_json::to_vec_pretty(&metrics).unwrap(),
    );
    write("source.glb", &bytes);
    write("front.png", &image);
    write("side.png", &texture::encode(&clay).unwrap());
    write("guides.json", &serde_json::to_vec_pretty(&guides).unwrap());
    write("relief.json", &serde_json::to_vec_pretty(&paired).unwrap());
    write("model.glb", &both.bytes);
    let rig = guides.expression_rig(&bytes, &image, paired).unwrap();
    write("rig.glb", &rig);
    if let Some(path) = out {
        let mut sheet = RgbImage::new(4 * 384, 3 * 384);
        for (col, points) in [
            &baseline.points,
            &single_mesh.points,
            &paired_mesh.points,
            &target,
        ]
        .into_iter()
        .enumerate()
        {
            for (row, yaw) in [0., 35., 90.].into_iter().enumerate() {
                let (_, img, _) = render(points, yaw);
                image::imageops::replace(&mut sheet, &img, 384 * col as i64, 384 * row as i64);
            }
        }
        sheet.save(path.join("comparison.png")).unwrap();
        turntable::review(&src, &read(&rig).unwrap(), &guides, &path);
    }
}
