//! Source-bound modeling. Every step reads the previous checked GLB, never a file.
use super::*;
use crate::{MeshEdit, ModelPreview, Pick, Recipe, checksum};
mod solid;

type Face = [u32; 3];
type Point = [f32; 3];
type Uv = [f32; 2];

fn checked(src: &Analysis) -> Check<()> {
    if src.points.len() > 1_000_000
        || src.faces.len() > 2_000_000
        || !cleanup::supported(&src.doc, src.bin, src.points.len(), src.faces.len() * 3)
    {
        return Err("Choose a Studio or Skeuos mesh within the editing budget.");
    }
    let q = &src.topology;
    if q.non_manifold + q.winding + q.degenerate != 0
        || src
            .report
            .quality
            .as_ref()
            .is_none_or(|r| r.texture_issue.is_some())
    {
        return Err(
            "Repair the mesh winding, degenerate faces, non-manifold edges or texture first.",
        );
    }
    Ok(())
}

fn pick(src: &Analysis, p: Pick) -> Check<Hit> {
    if p.x >= SIZE || p.y >= SIZE {
        return Err("Pick coordinates must be 0 to 383.");
    }
    let h = raster(src, &src.points, &Frame::new(&src.points)?, p.camera, None)?[p.y * SIZE + p.x];
    if h.face >= src.faces.len() {
        return Err("Pick a visible surface in the current view.");
    }
    Ok(h)
}

pub(super) struct Surface {
    pub(super) points: Vec<Point>,
    pub(super) uv: Vec<Uv>,
    pub(super) faces: Vec<Face>,
}

impl Surface {
    pub(super) fn load(src: &Analysis) -> Check<Self> {
        let data = view(&src.doc["bufferViews"][0], src.bin)?;
        let uv = if data.len() == src.points.len() * 32 {
            data.chunks_exact(32)
                .map(|v| {
                    std::array::from_fn(|k| {
                        let at = 24 + 4 * k;
                        f32::from_le_bytes(v[at..at + 4].try_into().unwrap())
                    })
                })
                .collect()
        } else {
            vec![[0.; 2]; src.points.len()]
        };
        Ok(Self {
            points: src.points.clone(),
            faces: src.faces.clone(),
            uv,
        })
    }

    fn pack(&self, src: &Analysis) -> Check<Vec<u8>> {
        if self.points.len() > 1_000_000
            || self.faces.len() > 2_000_000
            || self
                .points
                .iter()
                .flatten()
                .chain(self.uv.iter().flatten())
                .any(|v| !v.is_finite())
        {
            return Err("Invalid or oversized mesh result.");
        }
        let views = &src.doc["bufferViews"];
        let img = if views.get(2).is_some() {
            Some(view(&views[2], src.bin)?)
        } else {
            None
        };
        let mut ns = vec![[0.; 3]; self.points.len()];
        if img.is_some() {
            for &f in &self.faces {
                let n = normal(&self.points, f);
                for i in f {
                    let v = &mut ns[i as usize];
                    for k in 0..3 {
                        v[k] += n[k];
                    }
                }
            }
        }
        let mut vertices = Vec::new();
        for (i, p) in self.points.iter().enumerate() {
            vertices.extend(p.iter().flat_map(|x| x.to_le_bytes()));
            if img.is_some() {
                let n = ns[i];
                let l = len(n);
                if l == 0. {
                    return Err("Invalid normal after editing.");
                }
                vertices.extend(
                    n.map(|x| (x / l) as f32)
                        .into_iter()
                        .chain(self.uv[i])
                        .flat_map(f32::to_le_bytes),
                );
            }
        }
        let (lo, hi) = bounds(&self.points);
        let indices = self
            .faces
            .iter()
            .flatten()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        cleanup::pack(src.doc.clone(), vertices, indices, img, lo, hi)
    }

    // Interpolate only within a texture chart. Position duplicates at UV seams
    // remain separate indices but share exactly the same geometric midpoint.
    pub(super) fn interpolate(&mut self, f: Face, w: V, offset: V) -> u32 {
        let id = self.points.len() as u32;
        self.points.push(std::array::from_fn(|k| {
            (offset[k] + dot(w, f.map(|i| self.points[i as usize][k] as f64))) as f32
        }));
        self.uv.push(std::array::from_fn(|k| {
            dot(w, f.map(|i| self.uv[i as usize][k] as f64)) as f32
        }));
        id
    }

    fn subdivide(&mut self, levels: usize) -> Check<()> {
        if !(1..=2).contains(&levels) || self.faces.len() * 4usize.pow(levels as u32) > 2_000_000 {
            return Err("Use one or two subdivision levels within two million output faces.");
        }
        for _ in 0..levels {
            let mut edges = HashMap::new();
            for [a, b, c] in std::mem::take(&mut self.faces) {
                let [x, y, z] = [(a, b), (b, c), (c, a)].map(|(i, j)| {
                    *edges
                        .entry((i.min(j), i.max(j)))
                        .or_insert_with(|| self.interpolate([i, j, j], [0.5, 0.5, 0.], [0.; 3]))
                });
                self.faces
                    .extend([[a, x, z], [x, b, y], [y, c, z], [x, y, z]]);
                if self.points.len() > 1_000_000 {
                    return Err("Subdivision exceeds one million vertices.");
                }
            }
        }
        Ok(())
    }

    fn face(&mut self, src: &Analysis, p: Pick, mm: f64, inset: f64) -> Check<String> {
        let idx = pick(src, p)?.face;
        let f = self.faces[idx];
        let n = normal(&self.points, f);
        if !(0.001..=10000.).contains(&mm) || !(0.0..=0.9).contains(&inset) || len(n) == 0. {
            return Err("Use a positive distance up to 10000 mm and inset up to 0.9.");
        }
        let shift = n.map(|x| x / len(n) * mm / 1000.);
        let cap = [0, 1, 2].map(|i| {
            self.interpolate(
                f,
                std::array::from_fn(|j| inset / 3. + if i == j { 1. - inset } else { 0. }),
                shift,
            )
        });
        self.faces[idx] = cap;
        for i in 0..3 {
            let j = (i + 1) % 3;
            self.faces
                .extend([[f[i], f[j], cap[j]], [f[i], cap[j], cap[i]]]);
        }
        solid::check_extrusion(src, idx, self)?;
        Ok(format!("Face {idx} raised {mm} mm · 6 side triangles"))
    }

    // Refit a connected patch to its fixed boundary, then replace every
    // affected triangle by three new triangles sharing the original rim.
    fn rebuild(&mut self, src: &Analysis, b: Brush, strength: f64) -> Check<String> {
        if !(0.01..=1.).contains(&strength) {
            return Err("Use 0.01 to 1 for rebuild strength.");
        }
        let graph = neighbors(src);
        let mask = select(src, &Frame::new(&src.points)?, b, &graph)?;
        let ids = &src.topology.canonical;
        let mut movable: Vec<_> = mask.iter().map(|&x| x > 0.).collect();
        for &([a, b], _) in &src.topology.defects {
            movable[a as usize] = false;
            movable[b as usize] = false;
        }
        let mut next = self.points.clone();
        for _ in 0..10 {
            for (i, &id) in ids.iter().enumerate() {
                let j = id as usize;
                if !movable[j] || graph[j].is_empty() {
                    continue;
                }
                let t = 0.45 * strength * mask[j];
                next[i] = std::array::from_fn(|k| {
                    let mean = graph[j]
                        .iter()
                        .map(|&q| self.points[q][k] as f64)
                        .sum::<f64>()
                        / graph[j].len() as f64;
                    ((1. - t) * self.points[i][k] as f64 + t * mean) as f32
                });
            }
            std::mem::swap(&mut self.points, &mut next);
        }
        let mut count = 0;
        for f in std::mem::take(&mut self.faces) {
            if !f.iter().any(|&i| movable[ids[i as usize] as usize]) {
                self.faces.push(f);
                continue;
            }
            if dot(normal(&src.points, f), normal(&self.points, f)) <= 0. {
                return Err("Rebuild would invert a face. Reduce the strength.");
            }
            count += 1;
            if count > 100_000 {
                return Err("Select a smaller patch.");
            }
            let c = self.interpolate(f, [1. / 3.; 3], [0.; 3]);
            let [x, y, z] = f;
            self.faces.extend([[x, y, c], [y, z, c], [z, x, c]]);
        }
        if count == 0 {
            return Err("No editable patch at this pick.");
        }
        Ok(format!(
            "Rebuilt {count} triangles · {} replacement triangles",
            3 * count
        ))
    }
}

pub(crate) fn construct(recipe: &Recipe, input: &[u8], edits: &[MeshEdit]) -> Check<ModelPreview> {
    use MeshEdit::*;
    if !(1..=8).contains(&edits.len()) {
        return Err("Use 1 to 8 edits per mesh recipe.");
    }
    let original = read(input)?;
    checked(&original)?;
    let mut bytes = input.to_vec();
    let mut checks = vec![];
    let mut read_only = false;
    let mut overlay = None;
    for (index, edit) in edits.iter().enumerate() {
        let src = read(&bytes)?;
        let mut mesh = Surface::load(&src)?;
        let mut boundary = src.topology.boundary;
        let mut candidate = None;
        let message = match edit {
            Inspect => {
                read_only = true;
                "Pick a visible surface to start editing.".into()
            }
            Brush {
                brush,
                operation,
                strength,
            } => {
                if Recipe::region(&bytes, *brush, *operation, *strength).is_none() {
                    return Err("Only source-independent brush operations can be replayed.");
                }
                let r = review(&bytes, Some(*brush), *operation, *strength, &[])?;
                candidate = Some(r.candidate.ok_or("Brush did not change geometry.")?);
                format!("Brush moved {} vertices", r.moved)
            }
            Subdivide { levels } => {
                mesh.subdivide(*levels)?;
                boundary *= 1 << levels;
                format!("Subdivision · {} triangles", mesh.faces.len())
            }
            ExtrudeFace { pick, distance_mm } => mesh.face(&src, *pick, *distance_mm, 0.)?,
            BevelFace {
                pick,
                distance_mm,
                inset,
            } => {
                if *inset < 0.01 {
                    return Err("Use a bevel inset from 0.01 to 0.9.");
                }
                mesh.face(&src, *pick, *distance_mm, *inset)?
            }
            Rebuild { brush, strength } => mesh.rebuild(&src, *brush, *strength)?,
            Fit {
                pick,
                steps,
                output,
            }
            | Attach {
                pick,
                steps,
                output,
            }
            | Cut {
                pick,
                steps,
                output,
            } => {
                let tool = Recipe::Assembly {
                    steps: steps.clone(),
                    output: output.clone(),
                }
                .preview(None)?;
                let part = read(&tool.bytes)?;
                read_only = matches!(edit, Fit { .. });
                if read_only {
                    overlay = Some(mesh.points.len());
                }
                solid::combine(
                    &mut mesh,
                    &src,
                    &part,
                    *pick,
                    read_only,
                    matches!(edit, Cut { .. }),
                )?
            }
        };
        checks.push(message);
        if read_only && index + 1 != edits.len() {
            return Err("A fit or inspection must be the final step.");
        }
        if matches!(edit, Inspect) {
            break;
        }
        let next = match candidate {
            Some(b) => b,
            None => mesh.pack(&src)?,
        };
        let out = read(&next)?;
        if !read_only {
            checked(&out)?;
            if out.topology.components != src.topology.components
                || out.topology.boundary != boundary
            {
                return Err(
                    "Edit would detach or merge components, or change unexpected boundaries.",
                );
            }
        }
        bytes = next;
    }
    let result = read(&bytes)?;
    let mut mask = vec![0.; result.points.len()];
    if let Some(start) = overlay {
        mask[start..].fill(1.);
    }
    let frame = Frame::new(&result.points)?;
    let images = render(&result, &result.points, &frame, &mask)?;
    let before = render(
        &original,
        &original.points,
        &frame,
        &vec![0.; original.points.len()],
    )?;
    let mut inspection = result.report;
    if let Some(q) = inspection.quality.as_mut() {
        q.defects = None;
    }
    let checksum = checksum(&bytes);
    if read_only {
        bytes.clear();
    }
    Ok(ModelPreview {
        collision_counts: Default::default(),
        recipe: recipe.clone(),
        inspection,
        checksum,
        images,
        before: Some(before),
        detail: None,
        scene: None,
        bytes,
        parts: vec![],
        checks,
        read_only,
    })
}
