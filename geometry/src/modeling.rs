//! Versioned, data-only recipes shared by the CLI, Studio and MCP.
//! Each extrusion ring lies in a distinct horizontal plane. Sections use mm.
use crate::{Brush, Mesh, MeshReport, Operation, inspect_glb, review};
use serde::{Deserialize, Serialize};
mod assembly;
pub use assembly::{PartInfo, Step};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    y: f64,
    x: f64,
    z: f64,
    width: f64,
    depth: f64,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Profile {
    Ellipse,
    Rectangle,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Recipe {
    #[serde(rename = "assembly.v1")]
    Assembly { steps: Vec<Step>, output: String },
    #[serde(rename = "extrude.v1")]
    Extrude {
        profile: Profile,
        segments: usize,
        subdivisions: usize,
        sections: Vec<Section>,
    },
    #[serde(rename = "mesh.v1")]
    Mesh {
        source: String,
        edits: Vec<MeshEdit>,
    },
    #[serde(rename = "region.v1")]
    Region {
        source: String,
        brush: Brush,
        operation: Operation,
        strength: f64,
    },
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub camera: crate::Camera,
    pub x: usize,
    pub y: usize,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MeshEdit {
    Inspect,
    Subdivide {
        levels: usize,
    },
    ExtrudeFace {
        pick: Pick,
        distance_mm: f64,
    },
    BevelFace {
        pick: Pick,
        distance_mm: f64,
        inset: f64,
    },
    Rebuild {
        brush: Brush,
        strength: f64,
    },
    Brush {
        brush: Brush,
        operation: Operation,
        strength: f64,
    },
    Fit {
        pick: Option<Pick>,
        steps: Vec<Step>,
        output: String,
    },
    Attach {
        pick: Option<Pick>,
        steps: Vec<Step>,
        output: String,
    },
    Cut {
        pick: Option<Pick>,
        steps: Vec<Step>,
        output: String,
    },
}

#[derive(Clone, Copy, Default, Serialize)]
pub struct CollisionCounts {
    pub overlaps: usize,
    pub unresolved: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPreview {
    pub recipe: Recipe,
    pub read_only: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    pub collision_counts: CollisionCounts,
    pub inspection: MeshReport,
    pub checksum: String,
    pub images: Vec<String>,
    pub before: Option<Vec<String>>,
    pub detail: Option<[String; 2]>,
    #[serde(skip)]
    pub bytes: Vec<u8>,
    #[serde(skip)]
    pub scene: Option<Vec<u8>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartInfo>,
}

// Detect accidental input mismatches. This is not an authenticity check.
pub fn checksum(bytes: &[u8]) -> String {
    format!("{:08x}-{}", crc32fast::hash(bytes), bytes.len())
}

impl Recipe {
    pub fn region(bytes: &[u8], brush: Brush, operation: Operation, strength: f64) -> Option<Self> {
        matches!(
            operation,
            Operation::Hair
                | Operation::Smooth
                | Operation::Sculpt
                | Operation::Define
                | Operation::Inflate
        )
        .then(|| Self::Region {
            source: checksum(bytes),
            brush,
            operation,
            strength,
        })
    }

    pub fn preview(&self, input: Option<&[u8]>) -> Result<ModelPreview, &'static str> {
        let render = |b: &[u8]| review(b, None, Operation::Inspect, 1., &[]).map(|r| r.images);
        let (bytes, images, before, detail) = match self {
            Self::Mesh { source, edits } => {
                let bytes = input.ok_or("Select the original model to edit.")?;
                if source != &checksum(bytes) {
                    return Err("This mesh recipe belongs to a different model.");
                }
                return crate::inspect::construct(self, bytes, edits);
            }
            Self::Assembly { steps, output } => {
                if input.is_some() {
                    return Err("An assembly does not require a source GLB.");
                }
                return assembly::build(self, steps, output);
            }
            Self::Extrude {
                profile,
                segments,
                subdivisions,
                sections,
            } => {
                if input.is_some() {
                    return Err("Extrusions are standalone parts. Omit the source model.");
                }
                let bytes = extrude(*profile, *segments, *subdivisions, sections)?.glb();
                let images = render(&bytes)?;
                (bytes, images, None, None)
            }
            Self::Region {
                source,
                brush,
                operation,
                strength,
            } => {
                let input = input.ok_or("Select the original model to replay this brush.")?;
                if source != &checksum(input) {
                    return Err(
                        "This recipe belongs to a different model. Select the original GLB.",
                    );
                }
                if Self::region(input, *brush, *operation, *strength).is_none() {
                    return Err("Replay supports smooth, hair, sculpt, define and inflate.");
                }
                let result = review(input, Some(*brush), *operation, *strength, &[])?;
                (
                    result.candidate.ok_or("No edit produced.")?,
                    result.images,
                    Some(render(input)?),
                    result
                        .original_detail
                        .zip(result.detail)
                        .map(|(a, b)| [a, b]),
                )
            }
        };
        let mut inspection = inspect_glb(&bytes)?;
        let q = inspection
            .quality
            .as_mut()
            .ok_or("Missing topology checks.")?;
        if before.is_none()
            && (q.components != 1
                || q.boundary_edges != 0
                || q.winding_conflicts != 0
                || q.non_manifold_edges != 0
                || inspection.degenerate_triangles != 0)
        {
            return Err("The part failed mesh checks. Increase the smallest dimensions.");
        }
        q.defects = None;
        Ok(ModelPreview {
            recipe: self.clone(),
            read_only: false,
            checks: vec![],
            collision_counts: CollisionCounts::default(),
            parts: vec![],
            scene: None,
            inspection,
            checksum: checksum(&bytes),
            images,
            before,
            detail,
            bytes,
        })
    }
}

fn extrude(
    profile: Profile,
    n: usize,
    rounds: usize,
    sections: &[Section],
) -> Result<Mesh, &'static str> {
    match profile {
        Profile::Rectangle if n != 4 => return Err("Use 4 segments for a rectangle."),
        Profile::Ellipse if !(8..=128).contains(&n) || n % 4 != 0 => {
            return Err("Use 8 to 128 ellipse segments in multiples of four.");
        }
        _ => {}
    }
    if !(2..=32).contains(&sections.len()) || rounds > 3 {
        return Err("Use 2–32 sections and 0–3 subdivision passes.");
    }
    for (i, s) in sections.iter().enumerate() {
        if ![s.x, s.y, s.z]
            .iter()
            .all(|v| (-10000.0..=10000.).contains(v))
            || ![s.width, s.depth]
                .iter()
                .all(|v| (0.1..=10000.).contains(v))
        {
            return Err("Use offsets within ±10000 mm and dimensions from 0.1 to 10000 mm.");
        }
        if i > 0 && s.y - sections[i - 1].y < 0.1 - 1e-9 {
            return Err("Order sections from bottom to top at least 0.1 mm apart.");
        }
    }
    // Corner cutting on the section path preserves the two end caps.
    let mut rows = sections.to_vec();
    for _ in 0..rounds {
        let mut next = vec![rows[0]];
        for pair in rows.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            for t in [0.25, 0.75] {
                let lerp = |a: f64, b: f64| a + (b - a) * t;
                next.push(Section {
                    x: lerp(a.x, b.x),
                    y: lerp(a.y, b.y),
                    z: lerp(a.z, b.z),
                    width: lerp(a.width, b.width),
                    depth: lerp(a.depth, b.depth),
                });
            }
        }
        next.push(*rows.last().unwrap());
        rows = next;
    }
    let mut mesh = Mesh {
        positions: Vec::new(),
        triangles: Vec::new(),
    };
    let index = |r: usize, i: usize| (r * n + i % n) as u32;
    for (r, s) in rows.iter().enumerate() {
        for i in 0..n {
            let (x, z) = match profile {
                Profile::Rectangle => [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)][i],
                Profile::Ellipse => {
                    let (sin, cos) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
                    (cos, sin)
                }
            };
            mesh.positions.push(
                [s.x + x * s.width / 2., s.y, s.z + z * s.depth / 2.].map(|v| (v / 1000.) as f32),
            );
            if r > 0 {
                let [a, b, c, d] = [
                    index(r - 1, i),
                    index(r, i),
                    index(r, i + 1),
                    index(r - 1, i + 1),
                ];
                mesh.triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    let last = rows.len() - 1;
    for i in 1..n - 1 {
        mesh.triangles
            .push([index(0, 0), index(0, i), index(0, i + 1)]);
        mesh.triangles
            .push([index(last, 0), index(last, i + 1), index(last, i)]);
    }
    Ok(mesh)
}
