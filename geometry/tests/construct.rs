use serde_json::{Value, json};
use skeuos::{ModelPreview, Recipe, checksum};

fn cube() -> Vec<u8> {
    serde_json::from_value::<Recipe>(json!({"kind":"assembly.v1","steps":[{"id":"base","op":"box","size":[40,40,40]}],"output":"base"})).unwrap().preview(None).unwrap().bytes
}
fn apply(src: &[u8], edits: Value) -> Result<ModelPreview, &'static str> {
    serde_json::from_value::<Recipe>(json!({"kind":"mesh.v1","source":checksum(src),"edits":edits}))
        .unwrap()
        .preview(Some(src))
}
fn pick() -> Value {
    json!({"camera":"front","x":157,"y":205})
}
fn tool(op: &str, z: f64) -> Value {
    json!({"op":op,"steps":[{"id":"pin","op":"box","size":[10,10,10]},{"id":"tool","op":"place","part":"pin","at":[0,0,z]}],"output":"tool"})
}
#[test]
fn source_bound_face_and_subdivision() {
    let src = cube();
    for op in ["extrudeFace", "bevelFace"] {
        let mut step = json!({"op":op,"pick":pick(),"distanceMm":2});
        if op == "bevelFace" {
            step["inset"] = json!(0.35);
        }
        let p = apply(&src, json!([step,{"op":"subdivide","levels":1}])).unwrap();
        assert_eq!(p.inspection.triangles, (12 + 6) * 4);
        assert_eq!(p.inspection.quality.unwrap().boundary_edges, 0);
        assert_eq!(p.recipe.preview(Some(&src)).unwrap().bytes, p.bytes);
        assert!(p.recipe.preview(Some(&p.bytes)).is_err());
    }
    assert!(apply(&src, json!([{"op":"subdivide","levels":3}])).is_err());
    assert!(
        apply(
            &src,
            json!([{"op":"extrudeFace","pick":{"camera":"front","x":1,"y":1},"distanceMm":2}])
        )
        .is_err()
    );
}
#[test]
fn fit_measures_overlap_and_never_stages_the_overlay() {
    let src = cube();
    for (z, msg) in [(20., "500.0000"), (45., "No measurable"), (0., "Contained")] {
        let p = apply(&src, json!([tool("fit", z)])).unwrap();
        assert!(p.read_only && p.bytes.is_empty());
        assert!(p.checks[0].contains(msg), "{:?}", p.checks);
        if z != 20. {
            assert!(apply(&src, json!([tool("attach", z)])).is_err());
        }
    }
    assert!(apply(&src, json!([tool("fit", 20.), tool("cut", 20.)])).is_err());
}
#[test]
fn picked_attachment_and_cut_are_closed_and_replayable() {
    let src = cube();
    for op in ["attach", "cut"] {
        let mut action = tool(op, 0.);
        action["pick"] = pick();
        let p = apply(&src, json!([action])).unwrap();
        assert!(p.checks[0].contains("50.00%"));
        assert_ne!(src, p.bytes);
        assert_eq!(p.recipe.preview(Some(&src)).unwrap().bytes, p.bytes);
        let q = p.inspection.quality.unwrap();
        assert_eq!(
            (
                q.components,
                q.boundary_edges,
                q.winding_conflicts,
                q.non_manifold_edges
            ),
            (1, 0, 0, 0)
        );
    }
}
#[test]
fn rebuild_a_connected_patch_and_replay_brush_sequence() {
    let src = cube();
    let b = json!({"camera":"front","x":192,"y":192,"radius":32});
    let p = apply(
        &src,
        json!([{"op":"subdivide","levels":2},{"op":"rebuild","brush":b,"strength":0.2},
      {"op":"brush","brush":b,"operation":"inflate","strength":0.2},
      {"op":"brush","brush":b,"operation":"smooth","strength":0.2}]),
    )
    .unwrap();
    assert!(p.inspection.triangles > 192);
    assert_eq!(p.recipe.preview(Some(&src)).unwrap().checksum, p.checksum);
}
#[test]
fn extrusion_cannot_cross_another_part() {
    let src = serde_json::from_value::<Recipe>(json!({"kind":"assembly.v1","steps":[
        {"op":"box","id":"a","size":[40,40,40]},{"op":"box","id":"b","size":[5,5,5]},
        {"op":"place","id":"obstacle","part":"b","at":[-9,2,28]},
        {"op":"group","id":"all","parts":["a","obstacle"]}],"output":"all"}))
    .unwrap()
    .preview(None)
    .unwrap()
    .bytes;
    // Front face of a box consists of two triangles. One of these two picks
    // raises the face underneath the small separate obstacle.
    assert!([80,302].iter().any(|x|matches!(apply(&src,json!([{"op":"extrudeFace","pick":{"camera":"front","x":x,"y":192},"distanceMm":8}])),Err(e) if e.contains("intersects"))));
}
