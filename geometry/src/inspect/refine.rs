//! CPU postprocessing of a single Studio output. Never run inference here.
use super::{Analysis, Check, cleanup, math::*, read, view};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
mod region;
pub use region::face;
pub(crate) use region::{assembly_views, construct};
mod texture;
pub use region::{Brush, Camera, Operation, Review, SharedReference, review};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewAngle {
    Rear,
    PositiveX,
    NegativeX,
}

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
    refine_with_view(bytes, options, reference, None)
}

pub fn refine_with_view(
    bytes: &[u8],
    options: RefineOptions,
    reference: Option<&[u8]>,
    additional: Option<(ViewAngle, &[u8])>,
) -> Check<Vec<u8>> {
    refine_with_views(bytes, options, reference, additional.as_slice())
}

pub fn refine_with_views(
    bytes: &[u8],
    options: RefineOptions,
    reference: Option<&[u8]>,
    additional: &[(ViewAngle, &[u8])],
) -> Check<Vec<u8>> {
    if !additional.is_empty() && !options.texture {
        return Err("Enable texture refinement to add a view.");
    }
    if additional.len() > 3 {
        return Err("Supply at most one image per camera angle.");
    }
    let mut views = additional.to_vec();
    views.sort_by_key(|v| v.0);
    for (i, &(angle, extra)) in views.iter().enumerate() {
        if reference == Some(extra) || views[..i].iter().any(|&(a, b)| a == angle || b == extra) {
            return Err("Choose a different image for each camera angle.");
        }
    }
    let additional = views;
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
        let reuse = reference.is_none() && q.refined_texture;
        if reuse
            && (additional.is_empty()
                || q.additional_view.is_some()
                || !q.additional_views.is_empty())
        {
            return Err("Load the matching reference to rebuild an already refined texture.");
        }
        let (mut atlas, projection) = if reuse {
            (texture::existing(old)?, None)
        } else {
            let mut p = texture::project(&points, &src.faces, min, max, old, reference)?;
            (std::mem::take(&mut p.atlas), Some(p))
        };
        let original_width = atlas.width() as f32;
        let charts = additional
            .iter()
            .map(|&(angle, bytes)| texture::add_view(&mut atlas, &points, &src.faces, angle, bytes))
            .collect::<Check<Vec<_>>>()?;
        let base_scale = original_width / atlas.width() as f32;
        let mut used = vec![0usize; charts.len()];
        let mut seams = texture::Seams::default();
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
        let old_scale = doc["asset"]["extras"]["skeuosBaseScale"]
            .as_f64()
            .unwrap_or(1.) as f32;
        for (face, f) in src.faces.iter().enumerate() {
            let rim = f
                .iter()
                .any(|&i| boundary[src.topology.canonical[i as usize] as usize]);
            let mut winner = 0;
            let mut best = 0.;
            if !rim {
                for (j, chart) in charts.iter().enumerate() {
                    if chart.scores[face] > best {
                        winner = j + 1;
                        best = chart.scores[face];
                    }
                }
            }
            if winner > 0 {
                used[winner - 1] += 1;
            }
            let read_uv = |i: usize, k: usize| {
                let at = i * 32 + 24 + k * 4;
                f32::from_le_bytes(vertices[at..at + 4].try_into().unwrap())
            };
            let rear = if rim {
                read_uv(f[0] as usize, 0) >= 0.5 * old_scale
            } else {
                projection.as_ref().is_some_and(|p| p.rear[face])
            };
            let mut corners = [[0.; 2]; 3];
            for (corner, &id) in f.iter().enumerate() {
                let i = id as usize;
                let record = &vertices[i * 32..i * 32 + 24];
                let [u, v] = if winner > 0 {
                    let [u, v] = charts[winner - 1].uv[i];
                    [u / atlas.width() as f32, v]
                } else {
                    let [u, v] = if let Some(p) = &projection {
                        let [x, y, _] = p.pixels[i];
                        [
                            (x + 0.5 + if rear { p.width } else { 0. }) / (2. * p.width),
                            (y + 0.5) / p.height,
                        ]
                    } else {
                        [read_uv(i, 0), read_uv(i, 1)]
                    };
                    [u * base_scale, v]
                };
                corners[corner] = [u, v];
                let index = *remap
                    .entry((record, u.to_bits(), v.to_bits()))
                    .or_insert_with(|| {
                        let index = (packed.len() / 32) as u32;
                        packed.extend_from_slice(record);
                        packed.extend(u.to_le_bytes());
                        packed.extend(v.to_le_bytes());
                        index
                    });
                indices.extend(index.to_le_bytes());
            }
            if !charts.is_empty() {
                seams.record(
                    f.map(|id| src.topology.canonical[id as usize]),
                    corners,
                    winner,
                );
            }
        }
        vertices = packed;
        if doc["asset"].get("extras").is_some_and(|v| !v.is_object()) {
            return Err("Unsupported asset metadata.");
        }
        doc["asset"]["extras"]["skeuosTexture"] = true.into();
        let extras = doc["asset"]["extras"].as_object_mut().unwrap();
        for key in ["skeuosView", "skeuosViews", "skeuosBaseScale", "skeuosFit"] {
            extras.remove(key);
        }
        if !charts.is_empty() {
            for (i, &n) in used.iter().enumerate() {
                if n == 0 {
                    return Err(match additional[i].0 {
                        ViewAngle::Rear => {
                            "No eligible rear triangles. Check the image and mesh openings."
                        }
                        ViewAngle::PositiveX => {
                            "No eligible +X triangles. Use a left-facing profile."
                        }
                        ViewAngle::NegativeX => {
                            "No eligible -X triangles. Use a right-facing profile."
                        }
                    });
                }
            }
            seams.feather(&mut atlas, &charts);
            let angles: Vec<_> = additional.iter().map(|v| v.0).collect();
            if angles.len() == 1 {
                extras.insert("skeuosView".into(), serde_json::json!(angles[0]));
            }
            extras.insert("skeuosViews".into(), serde_json::json!(angles));
            extras.insert("skeuosBaseScale".into(), base_scale.into());
            let stats:Vec<_>=charts.iter().enumerate().map(|(i,c)|serde_json::json!({
                "angle": angles[i], "triangles": used[i], "overlap": c.fit.overlap, "shift": c.fit.shift, "scale": c.fit.scale
            })).collect();
            extras.insert("skeuosFit".into(), stats.into());
        }
        png = texture::encode(&atlas)?;
        doc["images"][0]["mimeType"] = "image/png".into();
        Some(png.as_slice())
    } else {
        image
    };
    let result = cleanup::pack(doc, vertices, indices, texture, min, max)?;
    validate(&src, result)
}

fn validate(src: &Analysis, result: Vec<u8>) -> Check<Vec<u8>> {
    let q = src.report.quality.as_ref().unwrap();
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
