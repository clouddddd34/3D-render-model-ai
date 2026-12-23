use serde_json::json;
use skeuos::{Brush, Camera, Operation, Recipe};

#[test]
fn capped_box_has_correct_scale_and_outward_faces() {
    let recipe: Recipe = serde_json::from_value(json!({"kind":"extrude.v1","profile":"rectangle",
    "segments":4,"subdivisions":0,"sections":[
        {"x":0,"y":0,"z":0,"width":20,"depth":10},
        {"x":0,"y":30,"z":0,"width":20,"depth":10}
    ]}))
    .unwrap();
    let p = recipe.preview(None).unwrap();
    assert_eq!((p.inspection.vertices, p.inspection.triangles), (8, 12));
    assert_eq!(p.images.len(), 4);
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes[..4].try_into().unwrap());
    let bin = &p.bytes[28 + word(&p.bytes[12..]) as usize..];
    let positions: Vec<_> = bin[..96]
        .chunks_exact(4)
        .map(|b| f32::from_bits(word(b)) as f64)
        .collect();
    let mut volume = 0.;
    for tri in bin[96..].chunks_exact(12) {
        let [a, b, c] = [0, 4, 8].map(|i| 3 * word(&tri[i..]) as usize);
        for k in 0..3 {
            let (j, l) = ((k + 1) % 3, (k + 2) % 3);
            volume += positions[a + k]
                * (positions[b + j] * positions[c + l] - positions[b + l] * positions[c + j])
                / 6.;
        }
    }
    assert!((volume * 1e9 - 6000.).abs() < 0.001);
}

#[test]
fn lock_replays_and_subdivides() {
    let recipe: Recipe = serde_json::from_str(include_str!("../examples/lock.json")).unwrap();
    let preview = recipe.preview(None).unwrap();
    assert_eq!(preview.inspection.vertices, 32 * 6 * 4);
    assert_eq!(preview.inspection.triangles, 2 * 32 * 6 * 4 - 4);
    assert!(preview.before.is_none());
    let again: Recipe =
        serde_json::from_value(serde_json::to_value(&preview.recipe).unwrap()).unwrap();
    let next = again.preview(None).unwrap();
    assert_eq!(preview.bytes, next.bytes);
    assert_eq!(preview.images, next.images);
    assert_eq!(preview.checksum, next.checksum);
    let mut invalid: serde_json::Value =
        serde_json::from_str(include_str!("../examples/lock.json")).unwrap();
    for (key, value) in [
        ("segments", json!(127)),
        ("subdivisions", json!(4)),
        ("sections", json!([])),
        ("profile", json!("rectangle")),
    ] {
        let mut v = invalid.clone();
        v[key] = value;
        assert!(
            serde_json::from_value::<Recipe>(v)
                .unwrap()
                .preview(None)
                .is_err()
        );
    }
    invalid["sections"][1]["y"] = json!(0);
    assert!(
        serde_json::from_value::<Recipe>(invalid.clone())
            .unwrap()
            .preview(None)
            .is_err()
    );
    invalid["path"] = json!("other.glb");
    assert!(serde_json::from_value::<Recipe>(invalid).is_err());
}

#[test]
fn brush_requires_the_right_source_and_replays_the_preview() {
    let collar: skeuos::Part =
        serde_json::from_str(include_str!("../examples/collar.json")).unwrap();
    let bytes = collar.build().unwrap().glb();
    let brush = Brush {
        camera: Camera::Front,
        x: 192,
        y: 192,
        radius: 12.,
    };
    let data = Recipe::region(&bytes, brush, Operation::Sculpt, 0.5).unwrap();
    assert!(data.preview(None).is_err());
    assert!(data.preview(Some(b"different file")).is_err());
    assert!(Recipe::region(&bytes, brush, Operation::FitSheet, 1.).is_none());
    let edit = skeuos::review(&bytes, Some(brush), Operation::Sculpt, 0.5, &[]).unwrap();
    let replay = data.preview(Some(&bytes)).unwrap();
    assert_eq!(replay.images, edit.images);
    assert_eq!(
        replay.detail.unwrap(),
        [edit.original_detail.unwrap(), edit.detail.unwrap()]
    );
    assert_eq!(replay.bytes, edit.candidate.unwrap());
    assert_ne!(bytes, replay.bytes);
    assert_eq!(replay.before.unwrap().len(), 4);
}
