//! Phase 9.3e. Compare the original surface and exported morphs with a
//! single orthographic frame. This runs only for opt-in regression fixtures.
use super::*;
use serde_json::json;
use std::{fs, path::Path};

const YAWS: [i32; 5] = [-90, -35, 0, 35, 90];
const ROWS: [&str; 6] = [
    "Color",
    "Original clay",
    "Rig clay",
    "Wire",
    "Blink + gaze",
    "Jaw open",
];

fn coverage(hits: &[Hit], panels: [[usize; 2]; 3]) -> [usize; 4] {
    let mut counts = [0; 4];
    for h in hits.iter().filter(|h| h.face != usize::MAX) {
        if h.face >= panels[2][1] {
            counts[3] += 1; // Tooth and tongue triangles follow the lining.
        } else if let Some(k) = panels
            .iter()
            .position(|&[lo, hi]| (lo..hi).contains(&h.face))
        {
            counts[k] += 1;
        }
    }
    counts
}

fn aperture(hits: &[Hit], [lo, hi]: [usize; 2]) -> [usize; 4] {
    let [mut left, mut top, mut right, mut bottom] = [SIZE, SIZE, 0, 0];
    for (i, _) in hits
        .iter()
        .enumerate()
        .filter(|(_, h)| (lo..hi).contains(&h.face))
    {
        let (x, y) = (i % SIZE, i / SIZE);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + 1);
        bottom = bottom.max(y + 1);
    }
    assert!(left < right && top < bottom, "Missing frontal eye");
    [left, top, right - left, bottom - top]
}

// The forward envelope can include hair and clothing. Keep empty rows
// unknown instead of treating a missing silhouette as zero displacement.
fn profile(hits: &[Hit]) -> Vec<Option<usize>> {
    hits.chunks_exact(SIZE)
        .map(|row| row.iter().rposition(|h| h.face != usize::MAX))
        .collect()
}

pub(in crate::inspect::refine::region) fn review(
    src: &Analysis,
    rig: &Analysis,
    guides: &Guides,
    out: &Path,
) {
    let mut frame = crop_frame(&src.points, guides.crop).unwrap();
    // Keep space in front of the nose for the local Ultra fixture.
    frame.center[2] += 0.15 * frame.span / 0.91;
    let extras = &rig.doc["meshes"][0]["extras"];
    let panels: [[usize; 2]; 3] =
        serde_json::from_value(extras["facePanelTriangles"].clone()).unwrap();
    let channel = |name: &str| {
        extras["targetNames"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == name)
            .unwrap()
    };
    let blink =
        ["blinkLeft", "blinkRight", "leftLookRight", "rightLookRight"].map(|s| (channel(s), 1.));
    let jaw = [(channel("jawOpen"), 1.)];
    let mut sheet = RgbImage::new((SIZE * YAWS.len()) as u32, (SIZE * ROWS.len()) as u32);
    let mut results = json!({
        "tile":SIZE, "yaw":YAWS, "rows":ROWS, "source":guides.source,
        "center":frame.center, "width":frame.span / 0.91,
        "anchors": guides.anchors.map(|a| a.map(|p| p.point())),
        "channels":["eyeMinusX","eyePlusX","lining","teethAndTongue"]
    });
    for (col, yaw) in YAWS.into_iter().enumerate() {
        let (s, c) = (yaw as f64).to_radians().sin_cos();
        let mut put = |row: usize, image: &RgbImage| {
            image::imageops::replace(&mut sheet, image, (col * SIZE) as i64, (row * SIZE) as i64);
        };
        for (name, model, weights) in [
            ("source", src, &[][..]),
            ("neutral", rig, &[][..]),
            ("blink", rig, &blink[..]),
            ("jaw", rig, &jaw[..]),
        ] {
            let mut points = gallery::posed(model, weights);
            for p in &mut points {
                let [x, _, z] = sub(p.map(f64::from), frame.center);
                p[0] = (frame.center[0] + x * c + z * s) as f32;
                p[2] = (frame.center[2] + z * c - x * s) as f32;
            }
            let hits = raster(model, &points, &frame, Camera::Front, None).unwrap();
            let [clay, wire, color] = shade(model, &points, &hits, |_, _| {}).unwrap();
            if yaw == 90 && matches!(name, "source" | "neutral") {
                let edge = profile(&hits);
                assert!(
                    edge.iter().flatten().all(|&x| x < SIZE - 1),
                    "Clipped profile"
                );
                results["profileX"][name] = json!(edge);
            }
            if name == "source" {
                put(1, &clay);
                continue;
            }
            let visible = coverage(&hits, panels);
            results["pixels"][yaw.to_string()][name] = json!(visible);
            match name {
                "neutral" => {
                    put(0, &color);
                    put(2, &clay);
                    put(3, &wire);
                    if yaw == 0 {
                        results["frontEyes"] =
                            json!([aperture(&hits, panels[0]), aperture(&hits, panels[1])]);
                    }
                }
                "blink" => put(4, &color),
                "jaw" => put(5, &color),
                _ => unreachable!(),
            }
        }
    }
    let png = texture::encode(&sheet).unwrap();
    fs::write(out.join("angles.png"), &png).unwrap();
    fs::write(
        out.join("angles.json"),
        serde_json::to_vec_pretty(&results).unwrap(),
    )
    .unwrap();
    let html = include_str!("../../../../../examples/face-review.html")
        .replace("__DATA__", &results.to_string())
        .replace("__SHEET__", &STANDARD.encode(&png));
    fs::write(out.join("review.html"), html).unwrap();
    for yaw in YAWS {
        let counts = &results["pixels"][yaw.to_string()];
        assert_eq!(counts["blink"], json!([0, 0, 0, 0]), "Blink at {yaw}°");
        assert_eq!(counts["neutral"][2], 0, "Lining at {yaw}°");
        assert_eq!(counts["neutral"][3], 0, "Oral geometry at {yaw}°");
    }
    assert!(results["pixels"]["0"]["jaw"][3].as_u64().unwrap() > 0);
}

#[test]
fn visible_surfaces_exclude_background_and_skin() {
    let hits = [usize::MAX, 1, 2, 3, 4, 6, 7, 10, 11, 12].map(|face| Hit {
        face,
        depth: 0.,
        bary: [1., 0., 0.],
    });
    assert_eq!(coverage(&hits, [[2, 4], [6, 7], [10, 12]]), [2, 1, 2, 1]);
    assert_eq!(aperture(&hits, [2, 4]), [2, 0, 2, 1]);
    let mut row = vec![hits[0]; SIZE * 2];
    row[4] = hits[1];
    row[16] = hits[2];
    assert_eq!(profile(&row), [Some(16), None]);
}
