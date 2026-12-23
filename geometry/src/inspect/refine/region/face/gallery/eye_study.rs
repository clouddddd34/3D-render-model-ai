//! Render the serialized GLBs through the same camera and count visible
//! eye-panel pixels at five points in a blink, in both gaze directions.
use super::*;
use std::path::Path;

pub(super) fn compare(
    ch: &Character,
    bytes: &[u8],
    guides: &Guides,
    reference: &[u8],
    original: &Analysis,
    dir: &Path,
) {
    let mut style = EyeStyle::default();
    if ch.warm {
        style.iris = [42, 202, 181];
        style.size = 1.1;
    }
    let settings = Relief {
        eye_style: Some(style),
        ..Relief::default()
    };
    let output = guides.expression_rig(bytes, reference, settings).unwrap();
    fs::write(dir.join("illustrated.glb"), &output).unwrap();
    fs::write(
        dir.join("illustrated.json"),
        serde_json::to_vec_pretty(&settings).unwrap(),
    )
    .unwrap();
    let rig = read(&output).unwrap();
    let cel: Cel =
        serde_json::from_str(include_str!("../../../../../../examples/cel.json")).unwrap();
    assert!(cel.apply(bytes).is_err());
    let styled = cel.apply(&output).unwrap();
    let reopened = read(&styled).unwrap();
    assert_eq!(reopened.bin, rig.bin);
    let mut metadata = reopened.doc;
    assert_eq!(
        metadata["meshes"][0]["extras"]
            .as_object_mut()
            .unwrap()
            .remove("skeuosCel"),
        Some(json!(cel))
    );
    assert_eq!(metadata, rig.doc);
    fs::write(dir.join("cel.glb"), &styled).unwrap();
    let mist: Hair =
        serde_json::from_str(include_str!("../../../../../../examples/hair.json")).unwrap();
    let plum: Hair =
        serde_json::from_str(include_str!("../../../../../../examples/plum.json")).unwrap();
    let (style_hair, alternate) = if ch.warm { (mist, plum) } else { (plum, mist) };
    let with_hair = style_hair.apply(&styled).unwrap();
    let other = alternate.apply(&styled).unwrap();
    // Editing an existing style must reproduce the same file as applying it
    // to the source directly, without accumulating texture rows or locks.
    assert!(style_hair.apply(&other).unwrap() == with_hair);
    let edited = read(&with_hair).unwrap();
    assert_eq!(&edited.points[..rig.points.len()], rig.points.as_slice());
    assert_eq!(&edited.faces[..rig.faces.len()], rig.faces.as_slice());
    assert_eq!(edited.doc["animations"], rig.doc["animations"]);
    assert_eq!(edited.doc["skins"], rig.doc["skins"]);
    assert_eq!(edited.doc["meshes"][0]["extras"]["skeuosCel"], json!(cel));
    for i in 5..rig.doc["bufferViews"].as_array().unwrap().len() {
        assert!(
            view(&edited.doc["bufferViews"][i], edited.bin).unwrap()
                == view(&rig.doc["bufferViews"][i], rig.bin).unwrap()
        );
    }
    fs::write(dir.join("hair.glb"), &with_hair).unwrap();
    let extras = &rig.doc["meshes"][0]["extras"];
    assert_eq!(extras["eyeStyle"], json!(style));
    assert_eq!(rig.faces, original.faces);
    assert_eq!(
        extras["targetNames"],
        original.doc["meshes"][0]["extras"]["targetNames"]
    );
    let panels: [[usize; 2]; 3] =
        serde_json::from_value(extras["facePanelTriangles"].clone()).unwrap();
    let frame = Frame {
        center: [0., ch.eyes - 0.013, 0.],
        span: 0.91 * ch.spacing * 2.25,
    };
    let mut sheet = RgbImage::new(384 * 3, 208);
    for turn in [-30., 0., 30.] {
        for amount in [0., 1.] {
            let coverage = |model: &Analysis| {
                let points = rotated(model, turn, &[(2, 1.), (0, amount), (1, amount)], [0., 0.]);
                let hits = raster(model, &points, &frame, Camera::Front, None).unwrap();
                [0, 1].map(|i| {
                    let [a, b] = panels[i];
                    hits.iter().filter(|h| (a..b).contains(&h.face)).count()
                })
            };
            let before = coverage(&rig);
            let after = coverage(&edited);
            println!("Hair yaw {turn} blink {amount} panel pixels {before:?} -> {after:?}");
            if amount == 1. {
                assert_eq!(after, [0, 0]);
            } else {
                for i in 0..2 {
                    assert!(before[i] > 0 && after[i] * 10 >= before[i] * 8);
                }
            }
        }
    }
    for (col, (model, angle, weights)) in [
        (original, 0., vec![]),
        (&rig, 0., vec![]),
        (&rig, 26., vec![(2, 0.6), (5, 1.), (9, 1.)]),
    ]
    .into_iter()
    .enumerate()
    {
        let [color, _] = render(model, &frame, angle, &weights);
        image::imageops::replace(&mut sheet, &color, col as i64 * 384, -69);
    }
    sheet.save(dir.join("eyes.png")).unwrap();
    let close = Frame {
        center: [-ch.spacing * 0.5, ch.eyes + 0.004, 0.],
        span: 0.91 * ch.spacing * 0.72,
    };
    let mut strip = RgbImage::new(384 * 5, 208 * 2);
    let mut counts = json!({});
    for (row, dir_gaze) in [5, 6].into_iter().enumerate() {
        for yaw in [-35, 0, 35] {
            let mut previous = [usize::MAX; 2];
            for step in 0..=4 {
                let blink = step as f32 / 4.;
                let pose = [(0, blink), (1, blink), (dir_gaze, 1.), (dir_gaze + 4, 1.)];
                let points = rotated(&rig, yaw as f64, &pose, [0., 0.14]);
                let hits = raster(&rig, &points, &frame, Camera::Front, None).unwrap();
                let visible = [0, 1].map(|i| {
                    let [a, b] = panels[i];
                    hits.iter().filter(|h| (a..b).contains(&h.face)).count()
                });
                counts[yaw.to_string()][row.to_string()][step.to_string()] = json!(visible);
                for i in 0..2 {
                    assert!(
                        visible[i] < previous[i],
                        "Eye {i} at {yaw}°, step {step}: {visible:?} after {previous:?}"
                    );
                    assert_eq!(visible[i] == 0, step == 4);
                }
                previous = visible;
                if yaw == 0 {
                    let hits = raster(&rig, &points, &close, Camera::Front, None).unwrap();
                    let [_, _, image] = shade(&rig, &points, &hits, |_, _| {}).unwrap();
                    let tile = image::imageops::crop_imm(&image, 0, 74, 384, 208);
                    image::imageops::replace(&mut strip, &*tile, step * 384, row as i64 * 208);
                }
            }
        }
    }
    strip.save(dir.join("eye-blinks.png")).unwrap();
    fs::write(
        dir.join("eye-coverage.json"),
        serde_json::to_vec_pretty(&counts).unwrap(),
    )
    .unwrap();
}
