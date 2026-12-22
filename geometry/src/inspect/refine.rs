//! CPU postprocessing of a single Studio output. Never run inference here.
use super::{Analysis, Check, cleanup, math::*, read, view};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
mod texture;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct RefineOptions {
    pub surface: bool,
    pub texture: bool,
}

fn normal(points: &[[f32; 3]], face: [u32; 3]) -> V {
    let [a, b, c] = face.map(|i| points[i as usize].map(f64::from));
    cross(sub(b, a), sub(c, a))
}

// A pair of opposing Laplacian passes limits volume loss. Pin defects and
// strong creases, share displacement across UV duplicates and bound motion.
fn smooth(src: &Analysis) -> Check<Vec<[f32; 3]>> {
    let n = src.points.len();
    let ids = &src.topology.canonical;
    let mut ring = vec![Vec::new(); n];
    let mut pinned = vec![false; n];
    let mut directions = vec![None; n];
    for &(edge, _) in &src.topology.defects {
        for i in edge {
            pinned[i as usize] = true;
        }
    }
    for &f in &src.faces {
        let face = f.map(|i| ids[i as usize] as usize);
        let mut dir = normal(&src.points, f);
        let size = len(dir);
        if size == 0. {
            for i in face {
                pinned[i] = true;
            }
            continue;
        }
        dir = dir.map(|x| x / size);
        for k in 0..3 {
            let i = face[k];
            if dot(*directions[i].get_or_insert(dir), dir) < 0.6 {
                pinned[i] = true;
            }
            ring[i].extend([face[(k + 1) % 3], face[(k + 2) % 3]]);
        }
    }
    let orig: Vec<V> = src.points.iter().map(|p| p.map(f64::from)).collect();
    let mut max_move = vec![0.; n];
    for (i, r) in ring.iter_mut().enumerate() {
        r.sort_unstable();
        r.dedup();
        if r.len() < 3 || pinned[i] {
            continue;
        }
        max_move[i] = 0.18
            * r.iter()
                .map(|&j| len(sub(orig[i], orig[j])))
                .fold(f64::INFINITY, f64::min);
    }
    let mut current = orig.clone();
    for k in [0.5, -0.53, 0.5, -0.53] {
        let mut next = current.clone();
        for (i, r) in ring.iter().enumerate() {
            if max_move[i] == 0. {
                continue;
            }
            let mean: V = std::array::from_fn(|a| {
                r.iter().map(|&j| current[j][a]).sum::<f64>() / r.len() as f64
            });
            let delta = sub(mean, current[i]);
            next[i] = std::array::from_fn(|a| current[i][a] + k * delta[a]);
        }
        current = next;
    }
    let points: Vec<[f32; 3]> = ids
        .iter()
        .map(|&id| {
            let i = id as usize;
            let d = sub(current[i], orig[i]);
            let scale = (max_move[i] / len(d).max(1e-30)).min(1.);
            std::array::from_fn(|a| (orig[i][a] + d[a] * scale) as f32)
        })
        .collect();
    for &f in &src.faces {
        let a = normal(&src.points, f);
        let b = normal(&points, f);
        if len(a) > 0. && dot(a, b) <= 0.1 * dot(a, a) {
            return Err("Smoothing would collapse or flip a triangle. Try texture only.");
        }
    }
    Ok(points)
}

fn normals(src: &Analysis, points: &[[f32; 3]]) -> Vec<V> {
    let mut out = vec![[0.; 3]; points.len()];
    let ids = &src.topology.canonical;
    for &f in &src.faces {
        let n = normal(points, f);
        for i in f {
            let a = &mut out[ids[i as usize] as usize];
            for k in 0..3 {
                a[k] += n[k];
            }
        }
    }
    for n in &mut out {
        let length = len(*n);
        if length > 0. {
            *n = n.map(|v| v / length);
        }
    }
    out
}

pub fn refine_glb(
    bytes: &[u8],
    options: RefineOptions,
    reference: Option<&[u8]>,
) -> Check<Vec<u8>> {
    if !options.surface && !options.texture {
        return Err("Choose a refinement.");
    }
    let src = read(bytes)?;
    let q = src.report.quality.as_ref().unwrap();
    if !cleanup::supported(&src.doc, src.bin, src.points.len(), src.faces.len() * 3)
        || q.texture_issue.is_some()
    {
        return Err("Refinement requires a supported mesh and valid texture references.");
    }
    let views = &src.doc["bufferViews"];
    let mut vertices = view(&views[0], src.bin)?.to_vec();
    let mut indices = view(&views[1], src.bin)?.to_vec();
    let stride = vertices.len() / src.points.len();
    let image = if stride == 32 {
        Some(view(&views[2], src.bin)?)
    } else {
        None
    };
    let mut doc = src.doc.clone();
    let points = if options.surface {
        smooth(&src)?
    } else {
        src.points.clone()
    };
    let (min, max) = bounds(&points);
    if options.surface {
        if points == src.points && !options.texture {
            return Err("No eligible smooth regions on this mesh.");
        }
        let ns = normals(&src, &points);
        for (i, v) in vertices.chunks_exact_mut(stride).enumerate() {
            let n = ns[src.topology.canonical[i] as usize];
            for k in 0..3 {
                v[4 * k..4 * k + 4].copy_from_slice(&points[i][k].to_le_bytes());
                if stride == 32 && len(n) > 0. {
                    v[12 + 4 * k..16 + 4 * k].copy_from_slice(&(n[k] as f32).to_le_bytes());
                }
            }
        }
    }
    let png;
    let texture = if options.texture {
        let old = image.ok_or("This model has no Studio texture.")?;
        if reference.is_none() && doc["asset"]["extras"]["skeuosTexture"] == true {
            return Err("Load the matching reference to rebuild an already refined texture.");
        }
        let projection = texture::project(&points, &src.faces, min, max, old, reference)?;
        png = projection.png;
        let mut packed = Vec::new();
        let mut remap = HashMap::new();
        indices.clear();
        // Preserve the original chart on the one-ring of every opening. A
        // new seam there would prevent Phase 2 from safely capping the rim.
        let mut boundary = vec![false; points.len()];
        for &(pair, count) in &src.topology.defects {
            if count == 1 {
                for i in pair {
                    boundary[i as usize] = true;
                }
            }
        }
        for (f, mut rear) in src.faces.iter().zip(projection.rear) {
            if f.iter()
                .any(|&i| boundary[src.topology.canonical[i as usize] as usize])
            {
                let offset = f[0] as usize * 32 + 24;
                rear = f32::from_le_bytes(vertices[offset..offset + 4].try_into().unwrap()) >= 0.5;
            }
            for &id in f {
                let i = id as usize;
                let record = &vertices[i * 32..i * 32 + 24];
                let index = *remap.entry((record, rear)).or_insert_with(|| {
                    let index = (packed.len() / 32) as u32;
                    packed.extend_from_slice(record);
                    let [x, y, _] = projection.pixels[i];
                    let u = (x + 0.5 + if rear { projection.width } else { 0. })
                        / (2. * projection.width);
                    let v = (y + 0.5) / projection.height;
                    packed.extend(u.to_le_bytes());
                    packed.extend(v.to_le_bytes());
                    index
                });
                indices.extend(index.to_le_bytes());
            }
        }
        vertices = packed;
        if doc["asset"].get("extras").is_some_and(|v| !v.is_object()) {
            return Err("Unsupported asset metadata.");
        }
        doc["asset"]["extras"]["skeuosTexture"] = true.into();
        doc["images"][0]["mimeType"] = "image/png".into();
        Some(png.as_slice())
    } else {
        image
    };
    let result = cleanup::pack(doc, vertices, indices, texture, min, max)?;
    let after = super::inspect_glb(&result)?;
    let qa = after.quality.as_ref().unwrap();
    if qa.texture_issue.is_some()
        || qa.components != q.components
        || qa.boundary_edges != q.boundary_edges
        || qa.winding_conflicts != q.winding_conflicts
        || qa.non_manifold_edges != q.non_manifold_edges
        || after.degenerate_triangles != src.report.degenerate_triangles
        || after.triangles != src.report.triangles
    {
        return Err("Refinement changed mesh diagnostics. No copy was saved.");
    }
    Ok(result)
}
