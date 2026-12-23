use anyhow::{Result, ensure};
use fast_surface_nets::{SurfaceNetsBuffer, ndshape::RuntimeShape, surface_nets};
use image::{Rgb, RgbImage, RgbaImage, imageops};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    io::Cursor,
};

// Fill transparent pixels with the nearest foreground colors to avoid white fringes.
// The second half of the atlas estimates unseen surfaces from the outer edges.
fn atlas(crop: &RgbaImage) -> Result<Vec<u8>> {
    let resized = imageops::resize(crop, 512, 512, imageops::FilterType::Triangle);
    let mut tex = RgbImage::new(1024, 512);
    let mut visited = vec![false; 512 * 512];
    let mut queue = VecDeque::new();
    for (x, y, p) in resized.enumerate_pixels() {
        if p[3] >= 100 {
            tex.put_pixel(x, y, Rgb([p[0], p[1], p[2]]));
            visited[(y * 512 + x) as usize] = true;
            queue.push_back((x, y));
        }
    }
    ensure!(!queue.is_empty(), "Foreground too small for texturing");
    while let Some((x, y)) = queue.pop_front() {
        for (u, v) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if u >= 512 || v >= 512 {
                continue;
            }
            let seen = &mut visited[(v * 512 + u) as usize];
            if !*seen {
                *seen = true;
                tex.put_pixel(u, v, *tex.get_pixel(x, y));
                queue.push_back((u, v));
            }
        }
    }
    let mut back = RgbImage::new(512, 512);
    for (x, y, p) in back.enumerate_pixels_mut() {
        let t = x as f32 / 511.;
        *p = Rgb([0, 1, 2].map(|c| {
            let a = tex.get_pixel(0, y)[c] as f32;
            let b = tex.get_pixel(511, y)[c] as f32;
            (a * (1. - t) + b * t) as u8
        }));
    }
    let mut back = imageops::blur(&back, 6.);
    // Carry the silhouette colors around the sides before fading to the back estimate.
    let mut distance = vec![0u32; 512 * 512];
    for (x, y, p) in resized.enumerate_pixels() {
        let i = (y * 512 + x) as usize;
        if x > 0 && y > 0 && p[3] >= 100 {
            distance[i] = 1 + distance[i - 1].min(distance[i - 512]);
        }
    }
    for y in (0..512).rev() {
        for x in (0..512).rev() {
            let i = (y * 512 + x) as usize;
            distance[i] = if x == 511 || y == 511 {
                0
            } else {
                distance[i].min(1 + distance[i + 1].min(distance[i + 512]))
            };
            let fade = (distance[i] as f32 / 36.).min(1.);
            let edge = tex.get_pixel(x, y);
            let pixel = back.get_pixel_mut(x, y);
            for c in 0..3 {
                pixel[c] = (edge[c] as f32 * (1. - fade) + pixel[c] as f32 * fade) as u8;
            }
        }
    }
    imageops::replace(&mut tex, &back, 512, 0);
    let mut png = Cursor::new(Vec::new());
    tex.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

fn bounds(mesh: &SurfaceNetsBuffer) -> ([f32; 3], [f32; 3]) {
    let mut min = mesh.positions[mesh.indices[0] as usize];
    let mut max = min;
    for &index in &mesh.indices {
        let p = mesh.positions[index as usize];
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (min, max)
}

fn pad(data: &mut Vec<u8>, value: u8) {
    data.resize(data.len().next_multiple_of(4), value);
}

fn smooth_field(mut field: Vec<f32>, side: usize) -> Vec<f32> {
    // The outermost samples must be outside the solid to close the surface at the grid boundary.
    let mut next = vec![1.; field.len()];
    for stride in [1, side, side * side] {
        for z in 1..side - 1 {
            for y in 1..side - 1 {
                let start = (z * side + y) * side;
                for i in start + 1..start + side - 1 {
                    next[i] = (field[i - stride] + 2. * field[i] + field[i + stride]) * 0.25;
                }
            }
        }
        std::mem::swap(&mut field, &mut next);
        next.fill(1.);
    }
    field
}

// An alternating sign pattern around a grid square would generate four
// faces sharing one edge. Prefer a small change close to the zero set,
// and only flip a sample when its incident ambiguity count decreases.
fn resolve_pinches(field: &mut [f32], n: usize) -> usize {
    let axes = [(1, n), (1, n * n), (n, n * n)];
    let alternating = |a: f32, b: f32, c: f32, d: f32| {
        (a < 0.) == (d < 0.) && (b < 0.) == (c < 0.) && (a < 0.) != (b < 0.)
    };
    let flip = |v: f32| if v == 0. { -1e-5 } else { -v };
    let mut changed = 0;
    // The bounding shell is uniformly outside. Only inner squares can alternate.
    for z in 1..n - 1 {
        for y in 1..n - 1 {
            let start = (z * n + y) * n;
            for i in start + 1..start + n - 1 {
                for (a, b) in axes {
                    if !alternating(field[i], field[i + a], field[i + b], field[i + a + b]) {
                        continue;
                    }
                    let mut best = None;
                    for k in [i, i + a, i + b, i + a + b] {
                        let mut gain = 0;
                        for (u, v) in axes {
                            for x in [k - u, k + u] {
                                for y in [k - v, k + v] {
                                    let diagonal = field[x + y - k];
                                    gain += i32::from(alternating(
                                        field[k], field[x], field[y], diagonal,
                                    ));
                                    gain -= i32::from(alternating(
                                        flip(field[k]),
                                        field[x],
                                        field[y],
                                        diagonal,
                                    ));
                                }
                            }
                        }
                        let cost = field[k].abs();
                        if gain > 0 && best.is_none_or(|(_, old)| cost < old) {
                            best = Some((k, cost));
                        }
                    }
                    if let Some((k, _)) = best {
                        field[k] = flip(field[k]);
                        changed += 1;
                    }
                }
            }
        }
    }
    changed
}

// One occupied sample with no occupied face neighbor produces a detached
// 12-triangle speck. Retain every supported feature, even a two-sample part.
fn suppress_specks(field: &mut [f32], n: usize) -> usize {
    let mut count = 0;
    for z in 1..n - 1 {
        for y in 1..n - 1 {
            let start = (z * n + y) * n;
            for i in start + 1..start + n - 1 {
                if field[i] < 0.
                    && [1, n, n * n]
                        .iter()
                        .all(|&s| field[i - s] >= 0. && field[i + s] >= 0.)
                {
                    field[i] = -field[i];
                    count += 1;
                }
            }
        }
    }
    count
}

pub fn glb(field: Vec<f32>, side: usize, image: &RgbaImage, seed: u32) -> Result<Vec<u8>> {
    let mut mesh = SurfaceNetsBuffer::default();
    let mut field = smooth_field(field, side);
    let corrections = resolve_pinches(&mut field, side);
    println!("Resolved {corrections} ambiguous grid samples");
    if side > 97 {
        let count = suppress_specks(&mut field, side);
        println!("Filtered {count} isolated samples");
    }
    let grid = RuntimeShape::<u32, 3>::new([side as u32; 3]);
    surface_nets(&field, &grid, [0; 3], [side as u32 - 1; 3], &mut mesh);
    ensure!(!mesh.indices.is_empty(), "Model returned an empty surface");
    for p in &mut mesh.positions {
        *p = p.map(|v| (v / (side - 1) as f32 - 0.5) * 2.02);
    }
    let (min, max) = bounds(&mesh);
    ensure!((0..3).all(|i| max[i] > min[i]), "Degenerate mesh");
    let mut data = Vec::new();
    let mut indices = Vec::new();
    let mut vertices = HashMap::new();
    for face in mesh.indices.chunks_exact(3) {
        let rear = face
            .iter()
            .map(|&i| mesh.positions[i as usize][2])
            .sum::<f32>()
            < 0.;
        for &index in face {
            let id = *vertices.entry((index, rear)).or_insert_with(|| {
                let p = mesh.positions[index as usize];
                let n = mesh.normals[index as usize];
                let length = n.iter().map(|x| x * x).sum::<f32>().sqrt();
                let normal = if length > 1e-8 {
                    n.map(|v| v / length)
                } else {
                    [0., 1., 0.]
                };
                let u = (p[0] - min[0]) / (max[0] - min[0]);
                let v = (max[1] - p[1]) / (max[1] - min[1]);
                let uv = [
                    (0.5 + 511. * u) / 1024. + if rear { 0.5 } else { 0. },
                    (0.5 + 511. * v) / 512.,
                ];
                let id = (data.len() / 32) as u32;
                for value in p.into_iter().chain(normal).chain(uv) {
                    data.extend(value.to_le_bytes());
                }
                id
            });
            indices.extend(id.to_le_bytes());
        }
    }
    let vertex_bytes = data.len();
    data.extend(&indices);
    let texture_offset = data.len();
    let png = atlas(image)?;
    data.extend(&png);
    let count = vertices.len();
    println!(
        "Mesh: {count} vertices, {} triangles",
        mesh.indices.len() / 3
    );
    let doc = json!({
        "asset":{"version":"2.0","generator":"Creator3D","extras":{"creator3d":{"grid":side,"seed":seed}}},
        "scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},"indices":3,"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicFactor":0.0,"roughnessFactor":0.8}}],
        "textures":[{"source":0,"sampler":0}],"samplers":[{"wrapS":33071,"wrapT":33071}],
        "images":[{"bufferView":2,"mimeType":"image/png"}],
        "buffers":[{"byteLength":data.len()}],
        "bufferViews":[
            {"buffer":0,"byteLength":vertex_bytes,"byteStride":32,"target":34962},
            {"buffer":0,"byteOffset":vertex_bytes,"byteLength":indices.len(),"target":34963},
            {"buffer":0,"byteOffset":texture_offset,"byteLength":png.len()}
        ],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":count,"type":"VEC3","min":min,"max":max},
            {"bufferView":0,"byteOffset":12,"componentType":5126,"count":count,"type":"VEC3"},
            {"bufferView":0,"byteOffset":24,"componentType":5126,"count":count,"type":"VEC2"},
            {"bufferView":1,"componentType":5125,"count":indices.len()/4,"type":"SCALAR"}
        ]
    });
    let mut header = serde_json::to_vec(&doc)?;
    pad(&mut header, b' ');
    pad(&mut data, 0);
    let total = (28 + header.len() + data.len()) as u32;
    let mut file = b"glTF".to_vec();
    file.extend(2u32.to_le_bytes());
    file.extend(total.to_le_bytes());
    file.extend((header.len() as u32).to_le_bytes());
    file.extend(b"JSON");
    file.extend(header);
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(data);
    Ok(file)
}

#[test]
fn pinch_resolution_changes_the_weaker_diagonal_sample_only() {
    let mut grid = vec![1.; 125];
    let i = 62;
    grid[i] = -0.1;
    grid[i + 6] = -1.;
    assert_eq!(resolve_pinches(&mut grid, 5), 1);
    assert_eq!(grid[i], 0.1);
    assert_eq!(grid[i + 6], -1.);
    assert_eq!(resolve_pinches(&mut grid, 5), 0);
}

#[test]
fn specks_do_not_include_thin_connected_parts() {
    let mut grid = vec![1.; 125];
    for i in [31, 62, 63] {
        grid[i] = -1.;
    }
    assert_eq!(suppress_specks(&mut grid, 5), 1);
    assert!(grid[31] > 0. && grid[62] < 0. && grid[63] < 0.);
}

#[test]
fn positive_grid_boundary_has_all_six_quads() {
    let mut field = vec![1.; 125];
    field[3 + 3 * 5 + 3 * 25] = -1.;
    let grid = RuntimeShape::<u32, 3>::new([5; 3]);
    let mut mesh = SurfaceNetsBuffer::default();
    surface_nets(&field, &grid, [0; 3], [4; 3], &mut mesh);
    assert_eq!(mesh.indices.len(), 36);
}

#[test]
fn bounds_exclude_unreferenced_surface_grid_vertices() {
    // A boundary cell can contribute a position without contributing a triangle.
    let mesh = SurfaceNetsBuffer {
        positions: vec![[0., 9., 0.], [0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        indices: vec![1, 2, 3],
        ..Default::default()
    };
    assert_eq!(bounds(&mesh), ([0., 0., 0.], [1., 1., 0.]));
}
