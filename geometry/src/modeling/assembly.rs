//! A bounded, ordered program of named solids and rigid instances, in mm.
use super::{ModelPreview, Profile, Recipe, Section, checksum, extrude};
use crate::{Mesh, inspect_glb};
use boolmesh::{Mat3, Vec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

mod scene;
type Check<T> = Result<T, &'static str>;
type V = [f64; 3];

#[derive(Clone, Deserialize, Serialize)]
pub struct Step {
    id: String,
    #[serde(flatten)]
    action: Action,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Box {
        size: V,
    },
    Cylinder {
        diameter: f64,
        height: f64,
        segments: usize,
    },
    Sphere {
        diameter: f64,
        segments: usize,
    },
    Extrude {
        profile: Profile,
        segments: usize,
        subdivisions: usize,
        sections: Vec<Section>,
    },
    Place {
        part: String,
        at: V,
        #[serde(default)]
        rotate: V,
    },
    Union {
        a: String,
        b: String,
    },
    Subtract {
        a: String,
        b: String,
    },
    Intersect {
        a: String,
        b: String,
    },
    Group {
        parts: Vec<String>,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartInfo {
    pub name: String,
    pub triangles: usize,
    pub size_mm: V,
    pub volume_mm3: f64,
}

struct Solid {
    points: Vec<Vec3>,
    faces: Vec<[u32; 3]>,
}

#[derive(Clone)]
struct Instance {
    path: Vec<String>,
    solid: Arc<Solid>,
    rotation: Mat3,
    position: Vec3,
}

impl Instance {
    fn transformed(&self) -> Solid {
        Solid {
            points: self
                .solid
                .points
                .iter()
                .map(|p| self.rotation * *p + self.position)
                .collect(),
            faces: self.solid.faces.clone(),
        }
    }
}

impl Solid {
    fn from_mesh(mesh: Mesh) -> Self {
        Self {
            points: mesh
                .positions
                .iter()
                .map(|p| Vec3::from_array(p.map(|x| x as f64 * 1000.)))
                .collect(),
            faces: mesh.triangles,
        }
    }
    fn volume(&self) -> f64 {
        let origin = self.points[0];
        self.faces
            .iter()
            .map(|tri| {
                let [a, b, c] = tri.map(|i| self.points[i as usize] - origin);
                a.dot(b.cross(c)) / 6.
            })
            .sum()
    }
    fn manifold(&self) -> Check<Manifold> {
        let points: Vec<_> = self.points.iter().flat_map(|p| p.to_array()).collect();
        let faces: Vec<_> = self.faces.iter().flatten().map(|i| *i as usize).collect();
        Manifold::new(&points, &faces).map_err(|_| "The Boolean input is not a closed solid.")
    }
    fn append(&self, mesh: &mut Mesh) {
        let offset = mesh.positions.len() as u32;
        mesh.positions.extend(
            self.points
                .iter()
                .map(|p| (*p / 1000.).as_vec3().to_array()),
        );
        mesh.triangles
            .extend(self.faces.iter().map(|f| f.map(|i| i + offset)));
    }
}

fn dimensions(values: &[f64]) -> Check<()> {
    if values.iter().all(|v| (0.1..=10000.).contains(v)) {
        Ok(())
    } else {
        Err("Solid dimensions must be 0.1 to 10000 mm.")
    }
}

// Center primitives at the origin. Preserve double precision until export.
fn primitive(size: V, sides: usize, sphere: bool) -> Check<Solid> {
    dimensions(&size)?;
    if sides != 4 && (!(8..=96).contains(&sides) || sides % 4 != 0) {
        return Err("Round solids need 8–96 segments in multiples of four.");
    }
    let rows = if sphere { sides / 2 - 1 } else { 2 };
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let idx = |row: usize, j: usize| (row * sides + j % sides) as u32;
    for row in 0..rows {
        let (y, r) = if sphere {
            let phi = std::f64::consts::PI * ((row + 1) as f64 / (rows + 1) as f64 - 0.5);
            phi.sin_cos()
        } else {
            (row as f64 * 2. - 1., 1.)
        };
        for i in 0..sides {
            let (z, x) = if sides == 4 {
                [(1., 1.), (1., -1.), (-1., -1.), (-1., 1.)][i]
            } else {
                (std::f64::consts::TAU * i as f64 / sides as f64).sin_cos()
            };
            points.push(Vec3::new(x * r, y, z * r) * Vec3::from_array(size) * 0.5);
            if row > 0 {
                let [a, b, c, d] = [
                    idx(row - 1, i),
                    idx(row, i),
                    idx(row, i + 1),
                    idx(row - 1, i + 1),
                ];
                faces.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
    if sphere {
        let pole = points.len() as u32;
        points.extend([-Vec3::Y * size[1] * 0.5, Vec3::Y * size[1] * 0.5]);
        for i in 0..sides {
            faces.extend([
                [pole, idx(0, i), idx(0, i + 1)],
                [pole + 1, idx(rows - 1, i + 1), idx(rows - 1, i)],
            ]);
        }
    } else {
        for i in 1..sides - 1 {
            faces.extend([
                [idx(0, 0), idx(0, i), idx(0, i + 1)],
                [idx(1, 0), idx(1, i + 1), idx(1, i)],
            ]);
        }
    }
    Ok(Solid { points, faces })
}

fn checked(bytes: &[u8]) -> Check<crate::MeshReport> {
    let mut report = inspect_glb(bytes)?;
    let q = report
        .quality
        .as_mut()
        .ok_or("Missing assembly topology.")?;
    if q.boundary_edges + q.non_manifold_edges + q.winding_conflicts + report.degenerate_triangles
        != 0
    {
        return Err(
            "Invalid solid or coincident assembly edges. Adjust the cut, use union or allow clearance.",
        );
    }
    q.defects = None;
    Ok(report)
}

fn boolean(a: &Instance, b: &Instance, op: OpType) -> Check<Solid> {
    if a.solid.faces.len() + b.solid.faces.len() > 12000 {
        return Err("Boolean exceeds 12000 input triangles. Reduce segments.");
    }
    let left = a.transformed();
    let right = b.transformed();
    let va = left.volume();
    let vb = right.volume();
    // An empty or invalid backend result must never reach the library.
    let result = std::panic::catch_unwind(|| -> Check<Solid> {
        let mode = match op {
            OpType::Add => OpType::Add,
            OpType::Intersect => OpType::Intersect,
            OpType::Subtract => OpType::Subtract,
        };
        let out = compute_boolean(&left.manifold()?, &right.manifold()?, mode)
            .map_err(|_| "Boolean failed. Check overlapping faces and dimensions.")?;
        if out.ps.is_empty() || out.hs.is_empty() {
            return Err("The Boolean result is empty.");
        }
        if out.nf > 50000 || out.hs.iter().any(|h| h.tail >= out.ps.len()) {
            return Err("Invalid or oversized Boolean result.");
        }
        let faces = out
            .hs
            .chunks_exact(3)
            .map(|t| [t[0].tail as u32, t[1].tail as u32, t[2].tail as u32])
            .collect();
        Ok(Solid {
            points: out.ps,
            faces,
        })
    })
    .map_err(|_| "The solid operation could not be resolved.")??;
    let volume = result.volume();
    let eps = (va + vb) * 1e-9;
    if !volume.is_finite()
        || volume <= 0.
        || match op {
            OpType::Add => volume < va.max(vb) - eps || volume > va + vb + eps,
            OpType::Intersect => volume > va.min(vb) + eps,
            OpType::Subtract => volume > va + eps || volume < va - vb - eps,
        }
    {
        return Err("Boolean result has invalid volume.");
    }
    if matches!(op, OpType::Subtract) && (va - volume).abs() <= eps {
        return Err("Cut removed no measurable material. Check cutter position.");
    }
    let mut mesh = Mesh {
        positions: vec![],
        triangles: vec![],
    };
    result.append(&mut mesh);
    checked(&mesh.glb())?;
    Ok(result)
}

// Broad phase in world space, then measure actual shared volume for
// candidate pairs. Keep the check bounded even on heavily instanced groups.
fn collisions(
    items: &[Instance],
    info: &[PartInfo],
    bounds: &[(Vec3, Vec3)],
) -> (super::CollisionCounts, Vec<String>) {
    if items.len() < 2 {
        return (Default::default(), vec![]);
    }
    let mut budget = 100_000usize;
    let mut overlaps = 0;
    let mut unresolved = 0;
    let mut notes = vec![];
    for (i, &(lo, hi)) in bounds.iter().enumerate() {
        for (j, &(other_low, other_high)) in bounds[..i].iter().enumerate() {
            if lo.cmpge(other_high).any() || other_low.cmpge(hi).any() {
                continue;
            }
            let count = info[i].triangles + info[j].triangles;
            if count > budget || count > 12000 {
                unresolved += 1;
                continue;
            }
            budget -= count;
            let total = info[i].volume_mm3 + info[j].volume_mm3;
            match boolean(&items[i], &items[j], OpType::Add) {
                Ok(out) => {
                    let overlap = total - out.volume();
                    if overlap > total * 1e-9 {
                        overlaps += 1;
                        if notes.len() < 6 {
                            notes.push(format!(
                                "{} × {} · {:.4} mm³ overlap",
                                info[j].name, info[i].name, overlap
                            ));
                        }
                    }
                }
                Err(_) => unresolved += 1,
            }
        }
    }
    notes.insert(
        0,
        format!("Assembly · {overlaps} overlapping pairs · {unresolved} unresolved"),
    );
    (
        super::CollisionCounts {
            overlaps,
            unresolved,
        },
        notes,
    )
}

pub(super) fn build(recipe: &Recipe, steps: &[Step], output: &str) -> Check<ModelPreview> {
    if !(1..=96).contains(&steps.len()) {
        return Err("Use 1–96 modeling steps.");
    }
    let mut parts = BTreeMap::<&str, Vec<Instance>>::new();
    let mut budget = 250000usize;
    for step in steps {
        let id = step.id.as_str();
        if !(1..=40).contains(&id.len())
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            || parts.contains_key(id)
        {
            return Err("Use unique IDs of 1–40 letters, digits, underscores or hyphens.");
        }
        let get = |name: &str| {
            parts
                .get(name)
                .ok_or("Unknown part. Define each part before using it.")
        };
        let one = |name: &str| match get(name)?.as_slice() {
            [single] => Ok(single),
            _ => Err("Boolean inputs must be individual solids. Combine solids before grouping."),
        };
        let single = |solid| {
            vec![Instance {
                path: vec![id.to_owned()],
                solid: Arc::new(solid),
                rotation: Mat3::IDENTITY,
                position: Vec3::ZERO,
            }]
        };
        use Action::*;
        let instances = match &step.action {
            Box { size } => single(primitive(*size, 4, false)?),
            Cylinder {
                diameter,
                height,
                segments,
            } if *segments != 4 => single(primitive(
                [*diameter, *height, *diameter],
                *segments,
                false,
            )?),
            Sphere { diameter, segments } if *segments != 4 => {
                single(primitive([*diameter; 3], *segments, true)?)
            }
            Sphere { .. } | Cylinder { .. } => return Err("Use at least 8 round segments."),
            Extrude {
                profile,
                segments,
                subdivisions,
                sections,
            } => single(Solid::from_mesh(extrude(
                *profile,
                *segments,
                *subdivisions,
                sections,
            )?)),
            Place { part, at, rotate } => {
                if !at.iter().all(|x| x.abs() <= 10000.) || !rotate.iter().all(|x| x.abs() <= 360.)
                {
                    return Err("Place within ±10000 mm and rotate within ±360 degrees.");
                }
                let [x, y, z] = rotate.map(f64::to_radians);
                let rotation =
                    Mat3::from_rotation_z(z) * Mat3::from_rotation_y(y) * Mat3::from_rotation_x(x);
                let mut items = get(part)?.clone();
                for item in &mut items {
                    item.rotation = rotation * item.rotation;
                    item.position = rotation * item.position + Vec3::from_array(*at);
                    item.path[0] = id.to_owned();
                }
                items
            }
            Union { a, b } => single(boolean(one(a)?, one(b)?, OpType::Add)?),
            Subtract { a, b } => single(boolean(one(a)?, one(b)?, OpType::Subtract)?),
            Intersect { a, b } => single(boolean(one(a)?, one(b)?, OpType::Intersect)?),
            Group { parts: names } => {
                if !(2..=64).contains(&names.len()) {
                    return Err("Group 2–64 named parts.");
                }
                let mut items = Vec::new();
                for (i, name) in names.iter().enumerate() {
                    if names[..i].contains(name) {
                        return Err("Use place to give repeated parts distinct names.");
                    }
                    let children = get(name)?;
                    if items.len() + children.len() > 64 {
                        return Err("At most 64 instances per assembly.");
                    }
                    for child in children {
                        if child.path.len() >= 12 {
                            return Err("Maximum group depth is 12.");
                        }
                        let mut copy = child.clone();
                        copy.path.insert(0, id.to_owned());
                        items.push(copy);
                    }
                }
                items
            }
        };
        let count = instances.iter().map(|i| i.solid.faces.len()).sum::<usize>();
        if count > 100000 {
            return Err("Assembly exceeds 100000 triangles.");
        }
        budget = budget
            .checked_sub(count)
            .ok_or("Reduce the total number of steps or segments.")?;
        parts.insert(id, instances);
    }
    let items = parts
        .get(output)
        .ok_or("Set output to an existing step ID.")?;
    let mut mesh = Mesh {
        positions: vec![],
        triangles: vec![],
    };
    let mut info = vec![];
    let mut bounds = Vec::new();
    let mut colors = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let world = item.transformed();
        let low = world.points.iter().copied().reduce(Vec3::min).unwrap();
        let high = world.points.iter().copied().reduce(Vec3::max).unwrap();
        let volume = world.volume();
        if !volume.is_finite() || volume <= 0. {
            return Err("Invalid or zero part volume.");
        }
        bounds.push((low, high));
        info.push(PartInfo {
            name: item.path.join("/"),
            triangles: world.faces.len(),
            size_mm: (high - low).to_array(),
            volume_mm3: volume,
        });
        colors.extend(std::iter::repeat_n(scene::color(i), world.faces.len()));
        world.append(&mut mesh);
    }
    let bytes = mesh.glb();
    let inspection = checked(&bytes)?;
    let images = crate::inspect::assembly_views(&bytes, &colors)?;
    let scene = scene::encode(items)?;
    let (collision_counts, checks) = collisions(items, &info, &bounds);
    Ok(ModelPreview {
        collision_counts,
        recipe: recipe.clone(),
        checksum: checksum(&bytes),
        inspection,
        images,
        read_only: false,
        checks,
        parts: info,
        scene: Some(scene),
        bytes,
        before: None,
        detail: None,
    })
}
