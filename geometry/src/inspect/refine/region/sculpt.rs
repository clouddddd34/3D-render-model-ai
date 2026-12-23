//! Local relaxation with per-vertex line search and conservative edge flips.
use super::*;
use std::collections::HashSet;

fn plus(a: V, b: V) -> V {
    std::array::from_fn(|k| a[k] + b[k])
}
fn mul(v: V, f: f64) -> V {
    v.map(|x| x * f)
}
fn unit(v: V) -> V {
    mul(v, 1. / len(v).max(1e-30))
}
fn bounded(v: V, limit: f64) -> V {
    mul(v, (limit / len(v).max(1e-30)).min(1.))
}

// Recompute local normals at each pass. Store only incident faces so a thin
// triangle on one lock cannot force a smaller step on the entire ponytail.
pub(super) fn fair(
    src: &Analysis,
    graph: &[Vec<usize>],
    mask: &[f64],
    pinned: &[bool],
    op: Operation,
    strength: f64,
    targets: &[Target],
    frame: &Frame,
) -> Check<(Vec<[f32; 3]>, usize)> {
    let hair = matches!(op, Operation::Hair | Operation::GuidedHair);
    let guided = op == Operation::GuidedHair;
    let sculpt = op == Operation::Sculpt;
    let (lo, hi) = bounds(&src.points);
    let height = hi[1] as f64 - lo[1] as f64;
    let ids = &src.topology.canonical;
    let orig: Vec<V> = src.points.iter().map(|p| p.map(f64::from)).collect();
    let mut locked = pinned.to_vec();
    let mut incident = vec![Vec::new(); graph.len()];
    for &f in &src.faces {
        let [a, b, c] = f.map(|i| ids[i as usize] as usize);
        if mask[a] + mask[b] + mask[c] == 0. {
            continue;
        }
        let n = cross(sub(orig[b], orig[a]), sub(orig[c], orig[a]));
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            if len(n) == 0. {
                locked[i] = true;
            }
            if mask[i] > 0. {
                incident[i].push((j, k, n));
            }
        }
    }
    let active: Vec<_> = graph
        .iter()
        .enumerate()
        .filter_map(|(i, ring)| {
            if mask[i] == 0. || ring.len() < 3 || locked[i] {
                return None;
            }
            let mut lengths: Vec<_> = ring.iter().map(|&j| len(sub(orig[i], orig[j]))).collect();
            lengths.sort_unstable_by(f64::total_cmp);
            Some((i, lengths[lengths.len() / 2]))
        })
        .collect();
    let passes = if sculpt {
        6
    } else if hair {
        4 + (strength * 16.).round() as usize
    } else {
        2 + (strength * 8.).round() as usize
    };
    if active.iter().map(|&(i, _)| graph[i].len()).sum::<usize>() * passes > 35_000_000 {
        return Err("Narrow the brush for this dense mesh.");
    }
    // Diffuse the reference field across neighboring vertices first. Direct
    // application would imprint the discrete outline bands on the surface.
    let mut field = vec![[0.; 3]; orig.len()];
    if guided || sculpt {
        for &(i, scale) in &active {
            if sculpt {
                let n = unit(incident[i].iter().fold([0.; 3], |v, &(j, k, _)| {
                    plus(v, cross(sub(orig[j], orig[i]), sub(orig[k], orig[i])))
                }));
                field[i] = mul(n, scale * 1.6);
            } else {
                for t in targets {
                    let w = if matches!(t.camera, Camera::Front | Camera::Rear) {
                        0.5
                    } else {
                        1.
                    };
                    field[i] = plus(
                        field[i],
                        mul(t.correction(sub(orig[i], frame.center), height), w),
                    );
                }
                field[i] = bounded(field[i], frame.span * 0.009);
            }
        }
        let mut next = field.clone();
        for _ in 0..6 {
            for &(i, _) in &active {
                let mean = mul(
                    graph[i].iter().fold([0.; 3], |v, &j| plus(v, field[j])),
                    1. / graph[i].len() as f64,
                );
                next[i] = plus(mul(field[i], 0.3), mul(mean, 0.7));
            }
            std::mem::swap(&mut field, &mut next);
        }
    }
    let mut current = orig.clone();
    let mut step = vec![[0.; 3]; orig.len()];
    let bound = if sculpt {
        0.018
    } else if hair {
        0.014
    } else {
        0.008
    };
    for pass in 0..passes {
        for &(i, scale) in &active {
            let p = current[i];
            let n = unit(incident[i].iter().fold([0.; 3], |v, &(j, k, _)| {
                plus(v, cross(sub(current[j], p), sub(current[k], p)))
            }));
            let mut sum = [0.; 3];
            let mut total = 0.;
            let mut variation = 0.;
            for &j in &graph[i] {
                let edge = sub(current[j], p);
                let d = dot(n, edge);
                let flow = if hair {
                    1. + 1.6 * (edge[1] / len(edge).max(1e-30)).powi(2)
                } else {
                    1.
                };
                // Bilateral weights in surface distance and normal offset.
                let sigma = if hair { 1.1 } else { 0.5 };
                let w = flow
                    * (-0.5 * (dot(edge, edge) / 2.25 + (d / sigma).powi(2))
                        / (scale * scale).max(1e-30))
                    .exp();
                sum = plus(sum, mul(edge, w));
                total += w;
                variation += w * d.abs();
            }
            let avg = mul(sum, 1. / total.max(1e-20));
            let rough = (variation / (total * scale).max(1e-20) * 5.).min(1.);
            let normal_step = mul(n, dot(avg, n));
            let mut delta = if sculpt {
                mul(field[i], 1. / passes as f64)
            } else {
                // Small tangential relaxation keeps short adjacent edges usable.
                plus(
                    mul(normal_step, 0.36 + 0.49 * rough),
                    mul(sub(avg, normal_step), if hair { 0.27 } else { 0.12 }),
                )
            };
            if guided {
                delta = plus(delta, mul(field[i], 1. / passes as f64));
                delta[1] = 0.;
            }
            let weight = mask[i] * strength;
            let offset = plus(sub(p, orig[i]), mul(bounded(delta, scale * 0.48), weight));
            let cap = (scale * if hair { 2.5 } else { 2. }).min(bound * frame.span) * weight.sqrt();
            step[i] = sub(plus(orig[i], bounded(offset, cap)), p);
        }
        for t in 0..active.len() {
            let (i, _) = active[if pass % 2 == 0 {
                t
            } else {
                active.len() - 1 - t
            }];
            for attempt in 0..7 {
                // Check the exact f32 coordinates that will reach the GLB.
                let p =
                    plus(current[i], mul(step[i], 0.5f64.powi(attempt))).map(|x| x as f32 as f64);
                if incident[i].iter().all(|&(j, k, n)| {
                    let a = cross(sub(current[j], p), sub(current[k], p));
                    dot(n, a) > 0.24 * dot(n, n) && dot(a, a) < 9. * dot(n, n)
                }) {
                    current[i] = p;
                    break;
                }
            }
        }
    }
    let points = ids
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            if mask[c as usize] > 0. {
                current[c as usize].map(|v| v as f32)
            } else {
                src.points[i]
            }
        })
        .collect();
    Ok((points, passes))
}

fn quality(points: &[[f32; 3]], face: [u32; 3]) -> f64 {
    let [a, b, c] = face.map(|i| points[i as usize].map(f64::from));
    let denom = [sub(a, b), sub(b, c), sub(c, a)]
        .iter()
        .map(|&v| dot(v, v))
        .sum::<f64>();
    len(normal(points, face)) / denom.max(1e-30)
}

fn uv_area(buf: &[u8], face: [u32; 3]) -> f64 {
    let [[x, y], [u, v], [s, t]] = face.map(|id| {
        [24, 28].map(|offset| {
            let start = id as usize * 32 + offset;
            f32::from_le_bytes(buf[start..start + 4].try_into().unwrap()) as f64
        })
    });
    (u - x) * (t - y) - (v - y) * (s - x)
}

// One deterministic pass on disjoint quads. Only flip an interior diagonal
// when both new triangles face the same way and the worst shape improves.
pub(super) fn retessellate(
    src: &mut Analysis,
    points: &[[f32; 3]],
    graph: &[Vec<usize>],
    mask: &[f64],
    pinned: &[bool],
) -> Check<usize> {
    let buf = view(&src.doc["bufferViews"][0], src.bin)?;
    let textured = buf.len() == points.len() * 32;
    let ids = &src.topology.canonical;
    let mut seen = HashMap::<(u32, u32), (usize, u32)>::new();
    let mut occupied = HashSet::new();
    let mut count = 0;
    for f in 0..src.faces.len() {
        let face = src.faces[f];
        let available = |id: u32| {
            let i = ids[id as usize] as usize;
            mask[i] > 0.1 && !pinned[i] && !occupied.contains(&i)
        };
        if !face.iter().copied().all(available) {
            continue;
        }
        for k in 0..3 {
            let (a, b, c) = (face[k], face[(k + 1) % 3], face[(k + 2) % 3]);
            let Some(&(g, d)) = seen.get(&(b, a)) else {
                seen.insert((a, b), (f, c));
                continue;
            };
            let ci = ids[c as usize] as usize;
            let di = ids[d as usize] as usize;
            if !available(d) || ci == di || graph[ci].binary_search(&di).is_ok() {
                continue;
            }
            let old = [face, src.faces[g]];
            let new = [[c, a, d], [c, d, b]];
            let worst = |pair: [[u32; 3]; 2]| {
                pair.map(|tri| quality(points, tri))
                    .into_iter()
                    .fold(f64::INFINITY, f64::min)
            };
            if worst(new) <= 1.15 * worst(old) {
                continue;
            }
            let ns = old.map(|tri| unit(normal(points, tri)));
            if dot(ns[0], ns[1]) < 0.97
                || new
                    .iter()
                    .any(|&tri| ns.iter().any(|&n| dot(n, unit(normal(points, tri))) < 0.96))
            {
                continue;
            }
            if textured {
                let areas = old.map(|tri| uv_area(buf, tri));
                if areas[0] * areas[1] <= 0.
                    || new.iter().any(|&tri| uv_area(buf, tri) * areas[0] <= 0.)
                {
                    continue;
                }
            }
            src.faces[f] = new[0];
            src.faces[g] = new[1];
            for id in [a, b, c, d] {
                occupied.insert(ids[id as usize] as usize);
            }
            count += 1;
            break;
        }
    }
    Ok(count)
}

#[test]
fn improve_only_unlocked_quads() {
    let bytes = crate::Mesh {
        positions: vec![[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 0.5, 0.]],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    }
    .glb();
    let mut src = read(&bytes).unwrap();
    let points = src.points.clone();
    let graph = neighbors(&src);
    let original = src.faces.clone();
    assert_eq!(
        retessellate(
            &mut src,
            &points,
            &graph,
            &[1.; 4],
            &[true, false, false, false]
        )
        .unwrap(),
        0
    );
    assert_eq!(
        retessellate(&mut src, &points, &graph, &[1., 1., 1., 0.], &[false; 4]).unwrap(),
        0
    );
    assert_eq!(src.faces, original);
    assert_eq!(
        retessellate(&mut src, &points, &graph, &[1.; 4], &[false; 4]).unwrap(),
        1
    );
    assert!(src.faces.iter().all(|f| f.contains(&1) && f.contains(&3)));
}
