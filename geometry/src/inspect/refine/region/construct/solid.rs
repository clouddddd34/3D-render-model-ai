//! Solid integration uses positive-volume overlap in mm³. A contact alone
//! cannot make a valid attachment. UVs are per corner, including at seams.
use super::*;
use boolmesh::{Vec2, Vec3, prelude::*};

fn manifold(s: &Surface) -> Check<Manifold<Vec2>> {
    let pos = s
        .points
        .iter()
        .flatten()
        .map(|&x| if x == 0. { 0. } else { x as f64 * 1000. })
        .collect::<Vec<_>>();
    let idx = s
        .faces
        .iter()
        .flatten()
        .map(|&i| i as usize)
        .collect::<Vec<_>>();
    let uv = idx
        .iter()
        .map(|&i| Vec2::from_array(s.uv[i].map(f64::from)))
        .collect::<Vec<_>>();
    Manifold::new_with_values(&pos, &idx, &uv)
        .map_err(|_| "Solid operations need closed, consistently oriented inputs.")
}

fn volume(mesh: &Manifold<Vec2>) -> f64 {
    let origin = mesh.ps.first().copied().unwrap_or_default();
    mesh.hs
        .chunks_exact(3)
        .map(|t| {
            let p = |i: usize| mesh.ps[t[i].tail] - origin;
            p(0).dot(p(1).cross(p(2))) / 6.
        })
        .sum()
}

fn unpack(m: Manifold<Vec2>) -> Check<Surface> {
    if m.hs.len() != m.vals.len()
        || m.hs.len() % 3 != 0
        || m.hs.is_empty()
        || m.hs.len() > 1_500_000
    {
        return Err("Invalid or oversized solid result.");
    }
    let mut mesh = Surface {
        points: vec![],
        uv: vec![],
        faces: vec![],
    };
    let mut map = HashMap::new();
    for (face, t) in m.hs.chunks_exact(3).enumerate() {
        let mut f = [0; 3];
        for k in 0..3 {
            let id = t[k].tail;
            let p = m.ps.get(id).ok_or("Invalid solid vertex.")?;
            let uv = m.vals[face * 3 + k].to_array().map(|x| x as f32);
            f[k] = *map.entry((id, uv.map(f32::to_bits))).or_insert_with(|| {
                let i = mesh.points.len() as u32;
                mesh.points.push(p.to_array().map(|x| (x / 1000.) as f32));
                mesh.uv.push(uv);
                i
            });
        }
        mesh.faces.push(f);
    }
    Ok(mesh)
}

pub(super) fn combine(
    mesh: &mut Surface,
    src: &Analysis,
    part: &Analysis,
    anchor: Option<Pick>,
    fit: bool,
    cut: bool,
) -> Check<String> {
    if src.topology.boundary != 0
        || part.topology.components != 1
        || src.faces.len() > 250_000
        || part.faces.len() > 12_000
    {
        return Err(
            "Use a closed source up to 250k triangles and one solid tool up to 12k triangles.",
        );
    }
    let mut tool = Surface::load(part)?;
    let (offset, uv) = if let Some(p) = anchor {
        let h = pick(src, p)?;
        let f = src.faces[h.face];
        (
            std::array::from_fn::<_, 3, _>(|k| {
                dot(h.bary, f.map(|i| mesh.points[i as usize][k] as f64))
            }),
            std::array::from_fn(|k| dot(h.bary, f.map(|i| mesh.uv[i as usize][k] as f64)) as f32),
        )
    } else {
        let center = Frame::new(&tool.points)?.center;
        let d = |p: Point| len(sub(p.map(f64::from), center));
        let nearest = mesh
            .points
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| d(**a).total_cmp(&d(**b)))
            .unwrap()
            .0;
        ([0.; 3], mesh.uv[nearest])
    };
    for p in &mut tool.points {
        *p = std::array::from_fn(|k| (p[k] as f64 + offset[k]) as f32);
    }
    tool.uv.fill(uv);
    let (result, overlap, tool_volume, base_volume) = std::panic::catch_unwind(|| {
        let a = manifold(mesh)?;
        let b = manifold(&tool)?;
        let (va, vb) = (volume(&a), volume(&b));
        if !(va > 0. && vb > 0.) {
            return Err("Both solids must have outward winding and positive volume.");
        }
        let op = if cut { OpType::Subtract } else { OpType::Add };
        let out = compute_boolean(&a, &b, op)
            .map_err(|_| "Cannot resolve the overlap. Adjust the tool or simplify the source.")?;
        let v = volume(&out);
        let overlap = if cut { va - v } else { va + vb - v };
        if !overlap.is_finite()
            || v <= 0.
            || overlap < -vb * 1e-6
            || overlap > va.min(vb) + vb * 1e-6
        {
            return Err("Inconsistent solid volumes. Check the input geometry.");
        }
        Ok((out, overlap.max(0.), vb, va))
    })
    .map_err(|_| "The Boolean operation failed. Try a different placement.")??;
    let eps = tool_volume * 1e-6 + base_volume * 1e-12;
    let status = if overlap <= eps {
        "No measurable overlap"
    } else if overlap >= base_volume.min(tool_volume) - eps {
        "Contained solid"
    } else {
        "Partial overlap"
    };
    if fit {
        let n = mesh.points.len() as u32;
        mesh.faces
            .extend(tool.faces.iter().map(|f| f.map(|i| i + n)));
        mesh.uv.extend(tool.uv);
        mesh.points.extend(tool.points);
    } else {
        if overlap <= eps || overlap >= base_volume.min(tool_volume) - eps {
            return Err(
                "Place the tool partly through the surface. Separate, touching or contained solids are refused.",
            );
        }
        *mesh = unpack(result)?;
    }
    Ok(format!(
        "{status} · {overlap:.4} mm³ ({:.2}% of tool)",
        100. * overlap / tool_volume
    ))
}

// Separating axes for pairs of triangles, including in-plane axes for
// coplanar faces. Shrink new triangles infinitesimally to ignore shared rims.
fn crosses(a: [Vec3; 3], b: [Vec3; 3]) -> bool {
    let edges = |t: [Vec3; 3]| [t[1] - t[0], t[2] - t[1], t[0] - t[2]];
    let (u, v) = (edges(a), edges(b));
    let n = u[0].cross(u[1]);
    let m = v[0].cross(v[1]);
    let separated = |axis: Vec3| {
        let x = a.map(|p| axis.dot(p));
        let y = b.map(|p| axis.dot(p));
        let lo = |s: [f64; 3]| s.into_iter().fold(f64::INFINITY, f64::min);
        let hi = |s: [f64; 3]| s.into_iter().fold(f64::NEG_INFINITY, f64::max);
        hi(x) < lo(y) || hi(y) < lo(x)
    };
    !separated(n)
        && !separated(m)
        && !u
            .iter()
            .any(|&e| separated(n.cross(e)) || v.iter().any(|&d| separated(e.cross(d))))
        && !v.iter().any(|&d| separated(m.cross(d)))
}

pub(super) fn check_extrusion(src: &Analysis, id: usize, mesh: &Surface) -> Check<()> {
    let tri = |f: Face| f.map(|i| Vec3::from_array(mesh.points[i as usize].map(f64::from)));
    let cap = tri(mesh.faces[id]);
    let base = tri(src.faces[id]);
    let lo = cap.into_iter().chain(base).reduce(Vec3::min).unwrap();
    let hi = cap.into_iter().chain(base).reduce(Vec3::max).unwrap();
    let walls = std::iter::once(cap)
        .chain(mesh.faces[src.faces.len()..].iter().copied().map(tri))
        .map(|face| {
            let center = (face[0] + face[1] + face[2]) / 3.;
            face.map(|p| p.lerp(center, 1e-7))
        })
        .collect::<Vec<_>>();
    for (i, &f) in src.faces.iter().enumerate() {
        if i == id {
            continue;
        }
        let other = tri(f);
        if (0..3).any(|k| other.iter().all(|p| p[k] < lo[k]) || other.iter().all(|p| p[k] > hi[k]))
        {
            continue;
        }
        // A separate component may end up entirely inside the new volume.
        let inside = |p: Vec3| {
            let behind = |[a, b, c]: [Vec3; 3]| (p - a).dot((b - a).cross(c - a)) < 0.;
            behind([base[0], base[2], base[1]]) && walls.iter().copied().all(behind)
        };
        if walls.iter().any(|&t| crosses(t, other)) || other.into_iter().any(inside) {
            return Err(
                "Extrusion intersects another surface. Reduce the distance or change the pick.",
            );
        }
    }
    Ok(())
}
