use std::collections::HashMap;

pub(crate) struct Topology {
    pub canonical: Vec<u32>,
    pub defects: Vec<([u32; 2], u32)>,
    pub labels: Vec<u32>,
    pub largest: u32,
    pub removed: usize,
    pub components: usize,
    pub boundary: usize,
    pub non_manifold: usize,
    pub winding: usize,
    pub degenerate: usize,
}

fn root(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        let next = parent[i as usize];
        parent[i as usize] = parent[next as usize];
        i = next;
    }
    i
}

// Only diagnostics use position identity. The output writer always copies the
// original vertex records so one position may keep multiple normals and UVs.
pub(crate) fn analyze(points: &[[f32; 3]], faces: &[[u32; 3]]) -> Topology {
    let mut positions = HashMap::with_capacity(points.len());
    let canonical: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let key = p.map(|x| if x == 0.0 { 0 } else { x.to_bits() });
            *positions.entry(key).or_insert(i as u32)
        })
        .collect();
    drop(positions);
    let mut parent: Vec<u32> = (0..points.len() as u32).collect();
    let mut edges = HashMap::<(u32, u32), (u32, u32)>::new();
    let mut degenerate = 0;
    let mut labels = Vec::with_capacity(faces.len());
    for face in faces {
        let [a, b, c] = face.map(|i| canonical[i as usize]);
        // Shared vertices connect parts for the existing keep-largest operation.
        let r = root(&mut parent, a);
        for i in [b, c] {
            let other = root(&mut parent, i);
            parent[other as usize] = r;
        }
        labels.push(r);
        let delta = |i: u32| -> [f64; 3] {
            std::array::from_fn(|k| points[i as usize][k] as f64 - points[a as usize][k] as f64)
        };
        let [u, v, w] = delta(b);
        let [x, y, z] = delta(c);
        if [v * z - w * y, w * x - u * z, u * y - v * x] == [0.; 3] {
            degenerate += 1;
            continue;
        }
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let entry = edges.entry((from.min(to), from.max(to))).or_default();
            entry.0 += 1;
            entry.1 += u32::from(from < to);
        }
    }
    let mut counts = HashMap::new();
    for label in &mut labels {
        *label = root(&mut parent, *label);
        *counts.entry(*label).or_insert(0usize) += 1;
    }
    // Ties keep the first component in triangle order.
    let largest = *labels
        .iter()
        .min_by_key(|id| std::cmp::Reverse(counts[id]))
        .unwrap();
    let mut report = Topology {
        canonical,
        defects: Vec::new(),
        labels,
        largest,
        removed: faces.len() - counts[&largest],
        components: counts.len(),
        boundary: 0,
        non_manifold: 0,
        winding: 0,
        degenerate,
    };
    for ((a, b), (count, forward)) in edges {
        if count != 2 || forward != 1 {
            // A boundary is oriented in the direction required by its missing face.
            report
                .defects
                .push((if forward == 1 { [b, a] } else { [a, b] }, count));
        }
        match count {
            1 => report.boundary += 1,
            2 if forward != 1 => report.winding += 1,
            3.. => report.non_manifold += 1,
            _ => {}
        }
    }
    report.defects.sort_unstable();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_edges_and_vertex_contacts() {
        let p = [
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 1., 0.],
        ];
        let same = analyze(&p, &[[0, 1, 2], [0, 1, 3]]);
        assert_eq!((same.winding, same.boundary), (1, 4));
        let triple = analyze(&p, &[[0, 1, 2], [1, 0, 3], [0, 1, 4]]);
        assert_eq!(
            (triple.non_manifold, triple.boundary, triple.winding),
            (1, 6, 0)
        );
        let touch = analyze(&p, &[[0, 1, 2], [0, 3, 4]]);
        assert_eq!((touch.components, touch.boundary), (1, 6));
    }
}
