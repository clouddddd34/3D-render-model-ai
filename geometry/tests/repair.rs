use skeuos::{Mesh, RepairOptions, inspect_glb, repair_glb};
const FILL: RepairOptions = RepairOptions {
    fill_holes: true,
    split_edges: false,
};
const SPLIT: RepairOptions = RepairOptions {
    fill_holes: false,
    split_edges: true,
};

fn open_pyramid(height: f32) -> Mesh {
    Mesh {
        positions: vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0.5, 0.5, height],
        ],
        triangles: vec![[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]],
    }
}

#[test]
fn fill_small_closed_loop() {
    let glb = open_pyramid(30.).glb();
    let initial = inspect_glb(&glb).unwrap().quality.unwrap();
    assert_eq!(initial.defects.unwrap().open.len(), 4);
    assert!(repair_glb(&glb, SPLIT).is_err());
    let copy = repair_glb(&glb, FILL).unwrap();
    assert_eq!(copy, repair_glb(&glb, FILL).unwrap());
    assert_eq!(glb, open_pyramid(30.).glb());
    let report = inspect_glb(&copy).unwrap();
    let q = report.quality.unwrap();
    assert_eq!(
        (
            q.boundary_edges,
            q.non_manifold_edges,
            q.winding_conflicts,
            report.degenerate_triangles
        ),
        (0, 0, 0, 0)
    );
    assert_eq!((report.vertices, report.triangles), (6, 8));
    assert!(repair_glb(&copy, FILL).is_err());
}
#[test]
fn skip_large_openings_even_with_distant_geometry() {
    let mut mesh = open_pyramid(2.);
    mesh.positions
        .extend([[100., 0., 0.], [101., 0., 0.], [100., 1., 0.]]);
    mesh.triangles.push([5, 6, 7]);
    assert!(repair_glb(&mesh.glb(), FILL).is_err());
}
#[test]
fn skip_split_seams_and_inconsistent_orientation() {
    let mut mesh = open_pyramid(30.);
    mesh.positions.push(mesh.positions[0]);
    mesh.triangles[0][0] = 5;
    assert!(repair_glb(&mesh.glb(), FILL).is_err());
    let mut mesh = open_pyramid(30.);
    mesh.triangles[0].reverse();
    let glb = mesh.glb();
    assert_eq!(
        inspect_glb(&glb)
            .unwrap()
            .quality
            .unwrap()
            .defects
            .unwrap()
            .winding
            .len(),
        2
    );
    assert!(repair_glb(&glb, FILL).is_err());
}
#[test]
fn separate_two_tetrahedra_sharing_one_edge() {
    let glb = Mesh {
        positions: vec![
            [0., 0., 0.],
            [0., 0., 1.],
            [1., 0., 0.],
            [0., 1., 0.],
            [-1., 0., 0.],
            [0., -1., 0.],
        ],
        triangles: vec![
            [0, 1, 3],
            [1, 0, 2],
            [0, 3, 2],
            [1, 2, 3],
            [0, 1, 5],
            [1, 0, 4],
            [0, 5, 4],
            [1, 4, 5],
        ],
    }
    .glb();
    let before = inspect_glb(&glb).unwrap().quality.unwrap();
    assert_eq!(before.defects.unwrap().multiple.len(), 1);
    assert!(repair_glb(&glb, FILL).is_err());
    let copy = repair_glb(&glb, SPLIT).unwrap();
    let after = inspect_glb(&copy).unwrap();
    let q = after.quality.unwrap();
    assert_eq!(
        (
            q.components,
            q.non_manifold_edges,
            q.boundary_edges,
            q.winding_conflicts
        ),
        (2, 0, 0, 0)
    );
    assert_eq!((after.vertices, after.triangles), (8, 8));
    assert!(repair_glb(&copy, SPLIT).is_err());
}
#[test]
fn do_not_separate_unpaired_edges() {
    let glb = Mesh {
        positions: vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 1., 0.],
        ],
        triangles: vec![[0, 1, 2], [1, 0, 3], [0, 1, 4]],
    }
    .glb();
    assert!(repair_glb(&glb, SPLIT).is_err());
}
