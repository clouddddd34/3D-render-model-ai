use super::{Analysis, Check, cleanup, read, view};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairOptions {
    pub fill_holes: bool,
    pub split_edges: bool,
}

use super::math::*;
struct Edit {
    points: Vec<[f32; 3]>,
    faces: Vec<[u32; 3]>,
    data: Vec<u8>,
    stride: usize,
}
impl Edit {
    fn point(&self, i: u32) -> V {
        self.points[i as usize].map(f64::from)
    }
    fn set(&mut self, i: u32, p: V) {
        self.points[i as usize] = p.map(|x| x as f32);
        for (k, x) in p.into_iter().enumerate() {
            let start = i as usize * self.stride + 4 * k;
            self.data[start..start + 4].copy_from_slice(&(x as f32).to_le_bytes());
        }
    }
    fn duplicate(&mut self, i: u32) -> u32 {
        let index = self.points.len() as u32;
        let off = i as usize * self.stride;
        self.data.extend_from_within(off..off + self.stride);
        self.points.push(self.points[i as usize]);
        index
    }

    // Only cap simple, small, near-planar loops with a visible interior center.
    // Never interpolate across an existing seam or a branching boundary.
    fn fill(&mut self, src: &Analysis) {
        let mut next = BTreeMap::new();
        let mut incoming = BTreeSet::new();
        let mut skip = BTreeSet::new();
        let canon = &src.topology.canonical;
        for (i, &c) in canon.iter().enumerate() {
            if i as u32 != c {
                skip.insert(c);
            }
        }
        for &([a, b], count) in &src.topology.defects {
            if count != 1 {
                skip.extend([a, b]);
                continue;
            }
            if next.insert(a, b).is_some() {
                skip.insert(a);
            }
            if !incoming.insert(b) {
                skip.insert(b);
            }
        }
        // Measure against the component containing the opening. A remote
        // island or unused vertex must not inflate the hole size threshold.
        let mut ranges = HashMap::new();
        let mut adjacent = HashMap::new();
        for (face, &label) in src.faces.iter().zip(&src.topology.labels) {
            let (lo, hi) = ranges
                .entry(label)
                .or_insert(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
            let ids = face.map(|i| canon[i as usize]);
            for k in 0..3 {
                let p = self.point(ids[k]);
                for j in 0..3 {
                    lo[j] = lo[j].min(p[j]);
                    hi[j] = hi[j].max(p[j]);
                }
                if next.get(&ids[(k + 1) % 3]) == Some(&ids[k]) {
                    adjacent.insert(ids[(k + 1) % 3], (label, ids[(k + 2) % 3]));
                }
            }
        }
        while let Some((&first, _)) = next.first_key_value() {
            let mut ring = Vec::new();
            let mut at = first;
            while let Some(to) = next.remove(&at) {
                ring.push(at);
                at = to;
                if at == first {
                    break;
                }
            }
            if at != first
                || !(3..=64).contains(&ring.len())
                || ring.iter().any(|i| skip.contains(i))
            {
                continue;
            }
            let pts: Vec<_> = ring.iter().map(|&i| self.point(i)).collect();
            let (lo, hi) = ranges[&adjacent[&first].0];
            let limit = 0.06 * len(sub(hi, lo));
            let center = avg(&pts);
            let offsets: Vec<_> = pts.iter().map(|&p| sub(p, center)).collect();
            let radius = offsets.iter().copied().map(len).fold(0., f64::max);
            if radius * 2. > limit || radius <= 0. {
                continue;
            }
            let normals: Vec<_> = (0..ring.len())
                .map(|i| cross(offsets[i], offsets[(i + 1) % ring.len()]))
                .collect();
            let n = avg(&normals);
            if len(n) < radius * radius * 1e-6 {
                continue;
            }
            let n = n.map(|x| x / len(n));
            if offsets.iter().any(|&v| dot(v, n).abs() > radius * 0.12)
                || normals
                    .iter()
                    .any(|&v| dot(v, n) <= len(v) * 0.7 || len(v) < radius * radius * 1e-6)
            {
                continue;
            }
            // A simple fan sweeps once. Reject self-overlapping stars.
            let sweep: f64 = (0..ring.len())
                .map(|i| {
                    dot(n, normals[i]).atan2(
                        dot(offsets[i], offsets[(i + 1) % ring.len()])
                            - dot(offsets[i], n) * dot(offsets[(i + 1) % ring.len()], n),
                    )
                })
                .sum();
            if (sweep - std::f64::consts::TAU).abs() > 0.001 {
                continue;
            }
            // Reject a cap folding back onto an existing face.
            if ring.iter().enumerate().any(|(i, id)| {
                let edge = sub(pts[(i + 1) % pts.len()], pts[i]);
                let other = cross(sub(self.point(adjacent[id].1), pts[i]), edge);
                dot(other, normals[i]) < -0.9 * len(other) * len(normals[i])
            }) {
                continue;
            }
            let mid = self.duplicate(first);
            self.set(mid, center);
            if self.stride == 32 {
                let base = mid as usize * 32;
                for k in 0..5 {
                    let attr = if k < 3 {
                        n[k] as f32
                    } else {
                        (ring
                            .iter()
                            .map(|&i| {
                                let o = i as usize * 32 + 12 + 4 * k;
                                f32::from_le_bytes(self.data[o..o + 4].try_into().unwrap()) as f64
                            })
                            .sum::<f64>()
                            / ring.len() as f64) as f32
                    };
                    let o = base + 12 + 4 * k;
                    self.data[o..o + 4].copy_from_slice(&attr.to_le_bytes());
                }
            }
            for i in 0..ring.len() {
                self.faces.push([ring[i], ring[(i + 1) % ring.len()], mid]);
            }
        }
    }

    // Walk the triangle fans meeting each overloaded vertex. Match the two
    // sides of each solid by angular order, independent of UV vertex IDs.
    fn split(&mut self, src: &Analysis) {
        let canon = &src.topology.canonical;
        let candidates: BTreeSet<_> = src
            .topology
            .defects
            .iter()
            .filter(|(_, n)| *n == 4)
            .flat_map(|(e, _)| *e)
            .collect();
        let mut around: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (f, face) in src.faces.iter().enumerate() {
            for &i in face {
                let p = canon[i as usize];
                if candidates.contains(&p) {
                    around.entry(p).or_default().push(f);
                }
            }
        }
        'vertex: for (pivot, incident) in around {
            let origin = src.points[pivot as usize].map(f64::from);
            let point = |i: u32| src.points[i as usize].map(f64::from);
            let mut links = BTreeMap::new();
            let mut corners = Vec::new();
            for (local, &f) in incident.iter().enumerate() {
                let face = src.faces[f].map(|i| canon[i as usize]);
                let k = face.iter().position(|i| *i == pivot).unwrap();
                corners.push(k);
                for step in [1, 2] {
                    let j = face[(k + step) % 3];
                    let opposite = face[(k + 3 - step) % 3];
                    links.entry(j).or_insert_with(Vec::new).push((
                        local,
                        step == 1,
                        sub(point(opposite), origin),
                    ));
                }
            }
            let mut graph = vec![Vec::new(); incident.len()];
            for (j, sides) in links {
                if !matches!(sides.len(), 2 | 4) {
                    continue 'vertex;
                }
                let axis = sub(point(j), origin);
                let axis = axis.map(|x| x / len(axis));
                let mut taken = BTreeSet::new();
                for &(a, _, u) in sides.iter().filter(|s| s.1) {
                    // With outward winding, the interior sector runs clockwise
                    // from the forward face when looking down the edge axis.
                    let angle = |v: V| {
                        dot(axis, cross(v, u))
                            .atan2(dot(u, v) - dot(axis, u) * dot(axis, v))
                            .rem_euclid(std::f64::consts::TAU)
                    };
                    let Some(&(b, forward, v)) = sides
                        .iter()
                        .filter(|s| s.0 != a)
                        .min_by(|x, y| angle(x.2).total_cmp(&angle(y.2)))
                    else {
                        continue 'vertex;
                    };
                    if forward || !taken.insert(b) || angle(v) < 1e-6 {
                        continue 'vertex;
                    }
                    graph[a].push(b);
                    graph[b].push(a);
                }
                if taken.len() * 2 != sides.len() {
                    continue 'vertex;
                }
            }
            let mut seen = vec![false; incident.len()];
            let mut fans = Vec::new();
            for seed in 0..incident.len() {
                if seen[seed] {
                    continue;
                }
                let mut todo = vec![seed];
                let mut fan = Vec::new();
                while let Some(i) = todo.pop() {
                    if seen[i] {
                        continue;
                    }
                    seen[i] = true;
                    fan.push(i);
                    todo.extend(&graph[i]);
                }
                fans.push(fan);
            }
            if fans.len() < 2 {
                continue;
            }
            let mut coords = Vec::new();
            for fan in &fans {
                let neighbors: Vec<_> = fan
                    .iter()
                    .map(|&i| point(src.faces[incident[i]][(corners[i] + 1) % 3]))
                    .collect();
                let min = neighbors
                    .iter()
                    .map(|&p| len(sub(p, origin)))
                    .fold(f64::INFINITY, f64::min);
                let d = sub(avg(&neighbors), origin);
                if len(d) < min * 1e-6 {
                    continue 'vertex;
                }
                let scale = 0.015 * min / len(d);
                let p: V = std::array::from_fn(|k| origin[k] + d[k] * scale);
                if coords.iter().any(|&other| len(sub(other, p)) < min * 1e-5) {
                    continue 'vertex;
                }
                coords.push(p);
            }
            let mut used = BTreeSet::new();
            for (fan, p) in fans.into_iter().zip(coords) {
                let mut mapped = HashMap::new();
                for i in fan {
                    let f = incident[i];
                    let k = corners[i];
                    let id = src.faces[f][k];
                    let target = *mapped.entry(id).or_insert_with(|| {
                        if used.insert(id) {
                            id
                        } else {
                            self.duplicate(id)
                        }
                    });
                    self.set(target, p);
                    self.faces[f][k] = target;
                }
            }
        }
    }
}

pub fn repair_glb(bytes: &[u8], options: RepairOptions) -> Check<Vec<u8>> {
    let src = read(bytes)?;
    let q = src.report.quality.as_ref().unwrap();
    if q.texture_issue.is_some()
        || !cleanup::supported(&src.doc, src.bin, src.points.len(), src.faces.len() * 3)
    {
        return Err(
            "Repair requires a supported Studio or Skeuos mesh with valid texture references.",
        );
    }
    let views = &src.doc["bufferViews"];
    let data = view(&views[0], src.bin)?.to_vec();
    let stride = data.len() / src.points.len();
    let image = if stride == 32 {
        Some(view(&views[2], src.bin)?)
    } else {
        None
    };
    let mut edit = Edit {
        points: src.points.clone(),
        faces: src.faces.clone(),
        data,
        stride,
    };
    if options.fill_holes && q.boundary_edges > 0 && src.report.degenerate_triangles == 0 {
        edit.fill(&src);
    }
    if options.split_edges && q.non_manifold_edges > 0 && src.report.degenerate_triangles == 0 {
        edit.split(&src);
    }
    if edit.points == src.points {
        return Err(
            "No eligible small holes or separable edge fans found. Try a different repair.",
        );
    }
    for (old, new) in src.faces.iter().zip(&edit.faces) {
        let normal = |[a, b, c]: [V; 3]| cross(sub(b, a), sub(c, a));
        let before = normal(old.map(|i| src.points[i as usize].map(f64::from)));
        let after = normal(new.map(|i| edit.point(i)));
        if len(before) > 0. && dot(before, after) <= 0. {
            return Err("Repair would invert an existing triangle.");
        }
    }
    let (min, max) = bounds(&edit.points);
    let indices = edit
        .faces
        .into_iter()
        .flatten()
        .flat_map(u32::to_le_bytes)
        .collect();
    let output = cleanup::pack(src.doc, edit.data, indices, image, min, max)?;
    let after = super::inspect_glb(&output)?;
    let a = after.quality.as_ref().unwrap();
    if a.boundary_edges > q.boundary_edges
        || a.non_manifold_edges > q.non_manifold_edges
        || a.winding_conflicts > q.winding_conflicts
        || after.degenerate_triangles > src.report.degenerate_triangles
        || a.texture_issue.is_some()
        || (a.boundary_edges == q.boundary_edges && a.non_manifold_edges == q.non_manifold_edges)
    {
        return Err("No verified improvement. Try just one repair option.");
    }
    Ok(output)
}
