use serde_json::{Value, json};
use skeuos::{ModelPreview, Recipe};

fn run(value: Value) -> Result<ModelPreview, &'static str> {
    let r: Recipe = serde_json::from_value(value).map_err(|_| "bad recipe")?;
    r.preview(None)
}

fn two_boxes(op: &str, x: f64) -> Value {
    json!({"kind":"assembly.v1","output":"solid","steps":[
        {"id":"a","op":"box","size":[10,10,10]},
        {"id":"b","op":"place","part":"a","at":[x,0,0]},
        {"id":"solid","op":op,"a":"a","b":"b"}
    ]})
}

#[test]
fn coplanar_solids_have_correct_volumes() {
    for (op, expected) in [("union", 1400.), ("subtract", 400.), ("intersect", 600.)] {
        let p = run(two_boxes(op, 4.)).unwrap();
        assert!((p.parts[0].volume_mm3 - expected).abs() < 1e-6);
        assert_eq!(p.inspection.quality.unwrap().components, 1);
    }
}

#[test]
fn enforce_references_and_limits() {
    for (key, value) in [
        ("id", json!("a")),
        ("part", json!("later")),
        ("at", json!([7, 8])),
        ("rotate", json!([0, 740, 0])),
        ("path", json!("somefile")),
    ] {
        let mut bad = two_boxes("subtract", 4.);
        bad["steps"][1][key] = value;
        assert!(run(bad).is_err(), "{key}");
    }
    assert!(run(two_boxes("intersect", 13.)).is_err());
    assert!(run(two_boxes("subtract", 0.)).is_err());
    assert!(run(two_boxes("subtract", 13.)).is_err());
    let mut bad = two_boxes("union", 3.);
    bad["steps"][2] = json!({"id":"solid","op":"group","parts":["a","a"]});
    assert!(run(bad).is_err());
    let mut large = two_boxes("union", 4.);
    large["steps"] = json!(vec![large["steps"][0].clone(); 97]);
    assert!(run(large).is_err());
}

#[test]
fn three_drilled_holes_and_nested_instances() {
    let recipe: Recipe = serde_json::from_str(include_str!("../examples/bracket.json")).unwrap();
    let result = recipe.preview(None).unwrap();
    let q = result.inspection.quality.as_ref().unwrap();
    assert_eq!(
        (
            q.components,
            q.boundary_edges,
            q.non_manifold_edges,
            q.winding_conflicts
        ),
        (5, 0, 0, 0)
    );
    assert_eq!(result.images.len(), 4);
    assert_eq!(result.parts.len(), 5);
    let body = &result.parts[0];
    assert_eq!(body.name, "mount/bracket");
    assert_eq!(body.size_mm, [80., 40., 42.]);
    // Both flanges are 6 mm thick. The upright extends 34 mm above the base.
    let hole = 24. * 4.5_f64.powi(2) * (std::f64::consts::TAU / 48.).sin();
    let expected = 80. * 6. * (42. + 34.) - 3. * hole * 6.;
    assert!((body.volume_mm3 - expected).abs() < 1e-6);
    assert_eq!(result.parts[1].name, "mount/left/pin");
    assert_eq!(result.parts[4].name, "mount/right/washer");
    assert!((result.parts[1].volume_mm3 - result.parts[3].volume_mm3).abs() < 1e-6);
    let next = recipe.preview(None).unwrap();
    assert_eq!(result.checksum, next.checksum);
    assert_eq!(result.scene, next.scene);
    let bytes = result.scene.unwrap();
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
    assert_eq!(doc["nodes"][0]["name"], "mount");
    assert_eq!(doc["nodes"][0]["children"].as_array().unwrap().len(), 3);
    assert_eq!(doc["meshes"].as_array().unwrap().len(), 5);
}

#[test]
fn rotate_a_group_and_reuse_a_section_profile() {
    let mut lock: Value = serde_json::from_str(include_str!("../examples/lock.json")).unwrap();
    lock.as_object_mut().unwrap().remove("kind");
    lock["op"] = json!("extrude");
    lock["id"] = json!("lock");
    let p = run(json!({"kind":"assembly.v1","output":"tilted","steps":[lock,
        {"id":"bead","op":"sphere","diameter":10,"segments":32},
        {"id":"tip","op":"place","part":"bead","at":[0,60,0]},
        {"id":"pair","op":"group","parts":["lock","tip"]},
        {"id":"tilted","op":"place","part":"pair","at":[10,10,0],"rotate":[0,0,90]}
    ]}))
    .unwrap();
    assert_eq!(p.parts[0].name, "tilted/lock");
    assert!((p.parts[0].size_mm[0] - 48.).abs() < 0.0001);
    assert!((510.0..525.).contains(&p.parts[1].volume_mm3));
}

#[test]
fn group_overlap_is_measured_without_fusing_instances() {
    for (x, expected) in [(3., "1 overlapping"), (15., "0 overlapping")] {
        let mut recipe = two_boxes("union", x);
        recipe["steps"][2] = json!({"op":"group","id":"solid","parts":["a","b"]});
        let p = run(recipe).unwrap();
        assert_eq!(p.parts.len(), 2);
        assert!(p.checks[0].contains(expected), "{:?}", p.checks);
        if x == 3. {
            assert!(p.checks[1].contains("700.0000"));
        }
    }
}
