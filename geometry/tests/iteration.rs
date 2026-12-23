use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use skeuos::{Camera, Iteration, IterationPlan, Recipe, SharedReference};
use std::io::Cursor;

fn view(camera: Camera, width: u32) -> SharedReference {
    let img = RgbaImage::from_fn(120, 100, |x, y| {
        if (20..20 + width).contains(&x) && (30..70).contains(&y) {
            Rgba([72, 81, 95, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });
    let mut data = Cursor::new(vec![]);
    img.write_to(&mut data, ImageFormat::Png).unwrap();
    SharedReference::load(data.get_ref(), camera, false)
        .unwrap()
        .pop()
        .unwrap()
}
fn recipe(v: Value) -> Recipe {
    serde_json::from_value(v).unwrap()
}
fn block(x: i32, z: i32) -> Recipe {
    recipe(
        json!({"kind":"assembly.v1","steps":[{"id":"block","op":"box","size":[x,20,z]}],"output":"block"}),
    )
}
fn plan(budget: usize) -> IterationPlan {
    IterationPlan {
        goal: "Match two views at 20 mm height".into(),
        plan: vec!["Tune width and depth".into()],
        budget,
        target: 0.99,
    }
}
fn start(budget: usize) -> Iteration {
    Iteration::start(
        plan(budget),
        &[view(Camera::Front, 80), view(Camera::PositiveX, 40)],
        block(20, 10),
        None,
    )
    .unwrap()
}
#[test]
fn manual_and_assisted_use_identical_inputs() {
    let mut manual = start(4);
    manual.advance(1, Some(block(36, 18))).unwrap();
    let mut assisted = start(4);
    while assisted.report.stopped.is_none() {
        assisted
            .advance(assisted.report.history.len(), None)
            .unwrap();
    }
    println!(
        "manual {}\nassisted {}",
        json!(manual.report),
        json!(assisted.report)
    );
    assert_eq!(
        manual.report.history[0].checksum,
        assisted.report.history[0].checksum
    );
    assert_eq!(
        assisted.report.stopped,
        Some("Target reached in every view")
    );
    assert_eq!(assisted.report.best_step, 2);
    for i in 0..2 {
        assert!(
            assisted.report.history[2].scores[i].silhouette_iou
                > manual.report.history[1].scores[i].silhouette_iou
        );
    }
    assert_eq!(assisted.overlays().len(), 2);
    let saved = recipe(json!(assisted.best().recipe)).preview(None).unwrap();
    assert_eq!(saved.bytes, assisted.best().bytes);
}
#[test]
fn regression_in_one_camera_retains_last_good_step() {
    let mut r = start(4);
    r.advance(1, Some(block(25, 14))).unwrap();
    let checksum = r.best().checksum.clone();
    r.advance(2, Some(block(40, 13))).unwrap();
    assert_eq!(r.report.stopped, Some("A reference view regressed"));
    assert_eq!(r.report.best_step, 1);
    assert_eq!(r.best().checksum, checksum);
    assert!(!r.report.history[2].accepted);
    assert!(r.advance(3, Some(block(40, 20))).is_err());
}
#[test]
fn limits_stale_steps_and_invalid_attempts() {
    let mut r = start(1);
    assert!(r.advance(2, None).is_err());
    assert_eq!(r.report.history.len(), 1);
    r.advance(1, None).unwrap();
    assert_eq!(r.report.stopped, Some("Step budget reached"));
    assert!(r.advance(2, None).is_err());
    for candidate in [
        block(20, 10),
        block(-1, 20),
        recipe(json!({"kind":"assembly.v1","steps":[
        {"id":"a","op":"box","size":[20,20,20]},{"id":"b","op":"place","part":"a","at":[10,0,0]},
        {"id":"both","op":"group","parts":["a","b"]}],"output":"both"})),
    ] {
        let mut r = start(3);
        r.advance(1, Some(candidate)).unwrap();
        assert_eq!(r.report.best_step, 0);
        assert!(r.report.stopped.is_some());
        assert_eq!(r.report.history.len(), 2);
    }
}
#[test]
fn refuses_bad_masks_duplicate_cameras_and_invalid_budgets() {
    for refs in [
        vec![],
        vec![view(Camera::Front, 0)],
        vec![view(Camera::Front, 80), view(Camera::Front, 80)],
    ] {
        assert!(Iteration::start(plan(2), &refs, block(20, 10), None).is_err());
    }
    for n in [0, 9] {
        assert!(
            Iteration::start(plan(n), &[view(Camera::Front, 80)], block(20, 10), None).is_err()
        );
    }
}
#[test]
fn profile_fit_keeps_height_and_unobserved_axis() {
    let part = recipe(
        json!({"kind":"extrude.v1","profile":"rectangle","segments":4,"subdivisions":0,
        "sections":[{"y":0,"x":0,"z":0,"width":20,"depth":15},{"y":20,"x":0,"z":0,"width":20,"depth":15}]}),
    );
    let mut r = Iteration::start(plan(3), &[view(Camera::Front, 80)], part, None).unwrap();
    r.advance(1, None).unwrap();
    let result = json!(r.best().recipe);
    assert_eq!(result["sections"][1]["y"], 20.);
    assert_eq!(result["sections"][1]["depth"], 15.);
    assert_eq!(result["sections"][1]["width"], 30.);
}

#[test]
fn original_glb_is_pinned_and_a_rejected_edit_never_replaces_it() {
    let original = block(20, 10).preview(None).unwrap().bytes;
    let source = skeuos::checksum(&original);
    let base = recipe(json!({"kind":"mesh.v1","source":source,"edits":[{"op":"inspect"}]}));
    let mut run = Iteration::start(
        plan(2),
        &SharedReference::sample_block().unwrap(),
        base,
        Some(&original),
    )
    .unwrap();
    assert_eq!(run.best().bytes, original);
    let invalid = recipe(
        json!({"kind":"mesh.v1","source":"another model","edits":[{"op":"subdivide","levels":1}]}),
    );
    run.advance(1, Some(invalid)).unwrap();
    assert!(run.report.stopped.unwrap().contains("different model"));
    assert_eq!(run.best().bytes, original);
    assert!(run.best().read_only);
}

#[test]
fn mesh_proposal_can_improve_the_silhouette_and_replay_on_the_immutable_input() {
    let original = block(20, 10).preview(None).unwrap().bytes;
    let source = skeuos::checksum(&original);
    let mesh = |edit| recipe(json!({"kind":"mesh.v1","source":source,"edits":[edit]}));
    let mut run = Iteration::start(
        plan(2),
        &SharedReference::sample_block().unwrap(),
        mesh(json!({"op":"inspect"})),
        Some(&original),
    )
    .unwrap();
    let widening = mesh(
        json!({"op":"attach","steps":[{"id":"bar","op":"box","size":[40,18,9]}],"output":"bar"}),
    );
    run.advance(1, Some(widening)).unwrap();
    assert_eq!(run.report.best_step, 1, "{}", json!(run.report));
    assert!(!run.best().read_only);
    assert_eq!(
        run.best().bytes,
        run.best().recipe.preview(Some(&original)).unwrap().bytes
    );
    run.finish();
    assert!(run.advance(2, None).is_err());
}
