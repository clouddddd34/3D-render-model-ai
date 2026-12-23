//! Self-contained regression characters. Shape and paint are analytic,
//! so the gallery needs no image downloads, inference weights or private GLBs.
mod eye_study;
mod proportion_study;
use super::*;
use serde_json::json;
use std::{
    f64::consts::{PI, TAU},
    fs,
    path::PathBuf,
};

struct Character {
    warm: bool,
    width: f64,
    spacing: f64,
    eyes: f64,
    lips: f64,
}
impl Character {
    fn guides(&self, bytes: &[u8], src: &Analysis) -> (Guides, Vec<u8>) {
        let crop = Crop {
            center: [0.5, 0.1],
            width: 0.215,
        };
        let frame = crop_frame(&src.points, crop).unwrap();
        let reference = STANDARD.decode(views(bytes, crop).unwrap().color).unwrap();
        let d = self.spacing;
        let anchors = [
            [-0.755 * d, self.eyes],
            [-0.245 * d, self.eyes],
            [0.245 * d, self.eyes],
            [0.755 * d, self.eyes],
            [-0.24 * d, self.lips],
            [0.24 * d, self.lips],
            [0., 0.652],
        ]
        .map(|[x, y]| {
            let [x, y, _] = frame.pixel([x as f32, y as f32, 0.], Camera::Front);
            let model = [x as usize, y as usize];
            Some(Pair {
                model,
                reference: model.map(|n| n as f64 + 0.5),
                confidence: Confidence::Visible,
            })
        });
        let guides = Guides {
            source: checksum(bytes),
            reference: checksum(&reference),
            size: [384, 384],
            crop,
            anchors,
            checks: [None; 4],
        };
        (guides, reference)
    }
    fn surface(&self, u: f64, v: f64) -> V {
        let (s, c) = ((u - 0.5) * TAU).sin_cos();
        let (h, r) = ((0.5 - v) * PI).sin_cos();
        let taper = if self.warm { 0.19 } else { 0.075 };
        [
            self.width * r * s * (1. + taper * h),
            0.81 + 0.19 * h,
            0.15 * r * c,
        ]
    }
    fn paint(&self, u: f64, v: f64) -> Rgb<u8> {
        let [x, y, z] = self.surface(u, v);
        let mut skin = if self.warm {
            [193., 116., 83.]
        } else {
            [247., 182., 145.]
        };
        let hair = if self.warm {
            [52., 29., 48.]
        } else {
            [32., 54., 74.]
        };
        let mix = |a: [f64; 3], b: [f64; 3], t: f64| {
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
        };
        let ink = [37., 24., 41.];
        let flow = x + if self.warm {
            0.52 * (y - 0.88)
        } else {
            -0.61 * (y - 0.9)
        };
        let side = if self.warm { flow + 0.04 } else { 0.052 - flow };
        let line =
            0.923 - 0.48 * side.abs() + 0.01 * (flow * 94.).sin() + 0.005 * (flow * 177.).cos();
        // Anchor each temple lock to a longitude. The previous height-dependent
        // phase could leave detached flecks of hair on the cheek during a turn.
        let temple = (u - 0.5).abs() * TAU;
        let tip = 0.745 + 0.049 * ((temple - 0.96) / 0.38).abs().min(1.);
        if z < 0. || y > line.max(0.855) || (temple > 0.88 && y > tip) {
            let gloss = (-(y - 0.934 - 0.012 * (flow * 65.).cos()).powi(2) / 0.00045).exp();
            skin = mix(
                hair,
                if self.warm {
                    [228., 103., 79.]
                } else {
                    [64., 197., 199.]
                },
                0.14 + 0.23 * gloss + 0.066 * (flow * 165.).sin() + 0.041 * (flow * 530.).sin(),
            );
        } else {
            let dx = x.abs() - 0.5 * self.spacing;
            let dy = y - self.eyes;
            let t = dx / (self.spacing * 0.255);
            let arc = 1. - t * t;
            let w = self.spacing * 0.51;
            let q = (dy / w + 0.046 * arc).abs();
            skin = mix(
                skin,
                [216., 66., 77.],
                0.32 * (-(dx / 0.033).powi(2) - ((dy + 0.031) / 0.016).powi(2)).exp(),
            );
            if q < 0.22 * arc + 0.009 && arc > 0. {
                skin = [255., 241., 212.];
                let d = dx.hypot(dy + 0.002) / w;
                if d < 0.182 {
                    skin = mix(
                        ink,
                        if self.warm {
                            [64., 218., 189.]
                        } else {
                            [220., 134., 54.]
                        },
                        0.75 - dy * 24.,
                    );
                    if d > 0.157 || d < 0.089 {
                        skin = ink;
                    }
                    if (dx * x.signum() + 0.0032).hypot(dy - 0.001) < 0.0024 {
                        skin = [255., 255., 252.];
                    }
                }
                if dy > 0. && q > 0.165 * arc {
                    skin = ink;
                }
            }
            if t.abs() < 1.1
                && (dy - 0.022 - 0.008 * arc - 0.003 * t).abs() < 0.0038 * (1. - 0.56 * t.abs())
            {
                skin = hair;
            }
            if self.warm && dy < -0.014 && dy > -0.052 {
                for (i, (a, b)) in [
                    (0.032, 0.026),
                    (0.043, 0.034),
                    (0.052, 0.025),
                    (0.074, 0.035),
                    (0.085, 0.026),
                    (0.061, 0.041),
                    (0.048, 0.039),
                    (0.068, 0.029),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = (x.abs() - a).hypot(dy + b + 0.003 * x.signum() * (i as f64).cos());
                    skin = mix(skin, [99., 47., 39.], 0.72 * (-(r / 0.0018).powi(2)).exp());
                }
            }
            let nose = (x / 0.013).powi(2) + ((y - self.eyes + 0.051) / 0.012).powi(2);
            skin = mix(skin, [242., 100., 81.], 0.27 * (-nose).exp());
            if (x / (self.spacing * 0.234)).powi(2) + ((y - self.lips) / 0.0046).powi(2) < 1. {
                skin = [146., 52., 62.];
            }
        }
        Rgb(skin.map(|x| x as u8))
    }

    fn model(&self) -> Vec<u8> {
        let atlas = RgbImage::from_fn(2048, 1024, |x, y| {
            self.paint((x as f64 + 0.5) / 2048., (y as f64 + 0.5) / 1024.)
        });
        let mut points = vec![];
        let mut uv = vec![];
        let mut faces = vec![];
        // Front is +Z. Duplicate the rear seam for the two UV endpoints.
        for j in 0..=56 {
            for i in 0..=96 {
                let (u, v) = (i as f64 / 96., j as f64 / 56.);
                let mut p = self.surface(if i == 96 { 0. } else { u }, v);
                if j == 0 || j == 56 {
                    p[0] = 0.;
                    p[2] = 0.;
                }
                points.push(p.map(|a| a as f32));
                uv.push([u as f32, v as f32]);
                let id = j * 97 + i;
                if i > 0 && j > 0 {
                    if j < 56 {
                        faces.push([id - 98, id - 1, id]);
                    }
                    if j > 1 {
                        faces.push([id - 98, id, id - 97]);
                    }
                }
            }
        }
        let mut limb = |a: f32, b: f32, y0: f32, y1: f32, w: f32, d: f32| {
            let start = points.len() as u32;
            for (x, y) in [(a, y0), (b, y1)] {
                for j in 0..16 {
                    let (s, c) = (TAU * j as f64 / 16.).sin_cos();
                    points.push([x + w * s as f32, y, d * c as f32]);
                    uv.push([0.02, 0.5]);
                }
            }
            for i in 0..16 {
                let a = start + i;
                let b = start + (i + 1) % 16;
                faces.extend([[a, b, a + 16], [a + 16, b, b + 16]]);
            }
            for i in 1..15 {
                faces.extend([
                    [start, start + i + 1, start + i],
                    [start + 16, start + 16 + i, start + 17 + i],
                ]);
            }
        };
        limb(0., 0., -0.22, 0.57, 0.185, 0.12);
        limb(0., 0., 0.54, 0.69, 0.066, 0.061);
        for s in [-1., 1.] {
            limb(s * 0.45, s * 0.154, -0.08, 0.538, 0.048, 0.055);
            limb(s * 0.133, s * 0.094, -1., -0.19, 0.067, 0.078);
        }
        let (lo, hi) = bounds(&points);
        let mut ns = vec![[0.; 3]; points.len()];
        for &face in &faces {
            let n = normal(&points, face);
            for i in face {
                for k in 0..3 {
                    ns[i as usize][k] += n[k];
                }
            }
        }
        let mut vertices = vec![];
        for ((p, n), t) in points.iter().zip(ns).zip(uv) {
            vertices.extend(
                p.iter()
                    .copied()
                    .chain(n.map(|v| (v / len(n).max(1e-12)) as f32))
                    .chain(t)
                    .flat_map(f32::to_le_bytes),
            );
        }
        let indices = faces
            .iter()
            .flatten()
            .flat_map(|i| i.to_le_bytes())
            .collect();
        let doc = json!({"asset":{"version":"2.0","generator":"Creator3D"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},"indices":3,"material":0}]}],
        "buffers":[{}],"bufferViews":[{"buffer":0,"byteStride":32},{"buffer":0},{"buffer":0}],
        "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3"},{"bufferView":0,"byteOffset":12,"componentType":5126,"type":"VEC3"},{"bufferView":0,"byteOffset":24,"componentType":5126,"type":"VEC2"},{"bufferView":1,"componentType":5125,"type":"SCALAR"}],
        "images":[{"bufferView":2,"mimeType":"image/png"}],"textures":[{"source":0}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicFactor":0,"roughnessFactor":0.82}}]});
        cleanup::pack(
            doc,
            vertices,
            indices,
            Some(&texture::encode(&atlas).unwrap()),
            lo,
            hi,
        )
        .unwrap()
    }
}

pub(super) fn posed(src: &Analysis, weights: &[(usize, f32)]) -> Vec<[f32; 3]> {
    let mut points = src.points.clone();
    for &(index, w) in weights {
        let target = &src.doc["meshes"][0]["primitives"][0]["targets"][index];
        let sparse = &src.doc["accessors"][target["POSITION"].as_u64().unwrap() as usize]["sparse"];
        let data = |key: &str| {
            view(
                &src.doc["bufferViews"][sparse[key]["bufferView"].as_u64().unwrap() as usize],
                src.bin,
            )
            .unwrap()
        };
        for (id, val) in data("indices")
            .chunks_exact(4)
            .zip(data("values").chunks_exact(12))
        {
            let p = &mut points[u32::from_le_bytes(id.try_into().unwrap()) as usize];
            for k in 0..3 {
                p[k] += w * f32::from_le_bytes(val[4 * k..4 * k + 4].try_into().unwrap());
            }
        }
    }
    points
}

fn rotated(src: &Analysis, angle: f64, weights: &[(usize, f32)], pivot: [f64; 2]) -> Vec<[f32; 3]> {
    let mut points = posed(src, weights);
    let (s, c) = angle.to_radians().sin_cos();
    for p in &mut points {
        let (x, z) = (p[0] as f64 - pivot[0], p[2] as f64 - pivot[1]);
        p[0] = (x * c + z * s + pivot[0]) as f32;
        p[2] = (z * c - x * s + pivot[1]) as f32;
    }
    points
}

fn render(src: &Analysis, frame: &Frame, angle: f64, weights: &[(usize, f32)]) -> [RgbImage; 2] {
    let points = rotated(src, angle, weights, [0., 0.09]);
    let hits = raster(src, &points, frame, Camera::Front, None).unwrap();
    if angle == 0. && src.doc["meshes"][0]["extras"]["facePanelTriangles"].is_array() {
        let panels: [[usize; 2]; 3] =
            serde_json::from_value(src.doc["meshes"][0]["extras"]["facePanelTriangles"].clone())
                .unwrap();
        let full_blink = weights.contains(&(0, 1.)) && weights.contains(&(1, 1.));
        for [lo, hi] in &panels[..2] {
            let visible = hits.iter().filter(|h| (*lo..*hi).contains(&h.face)).count();
            if full_blink {
                assert_eq!(visible, 0);
            } else {
                assert!(visible > 100);
            }
        }
        let oral = hits
            .iter()
            .filter(|h| h.face != usize::MAX && h.face >= panels[2][1])
            .count();
        if weights.contains(&(4, 1.)) {
            assert!(oral > 20);
        } else if !weights.iter().any(|&(k, _)| k == 4) {
            assert_eq!(oral, 0);
        }
    }
    let [mut clay, _, mut color] = shade(src, &points, &hits, |_, _| {}).unwrap();
    let ns = normals(src, &points);
    for (i, h) in hits.iter().enumerate() {
        let (x, y) = ((i % SIZE) as u32, (i / SIZE) as u32);
        if h.face == usize::MAX {
            let bg = Rgb([23, 33, 49]);
            color.put_pixel(x, y, bg);
            clay.put_pixel(x, y, bg);
            continue;
        }
        let tri = src.faces[h.face].map(|v| src.topology.canonical[v as usize] as usize);
        let n = std::array::from_fn(|k| dot(h.bary, tri.map(|j| ns[j][k])));
        let light = 0.55 + 0.54 * dot(n, [-0.44, 0.48, 0.76]).max(0.);
        let edge = 0.34 * (1. - n[2].abs()).powi(3);
        let shade = |rgb: [u8; 3]| {
            Rgb(std::array::from_fn(|k| {
                (rgb[k] as f64 * light + edge * [95., 165., 220.][k]) as u8
            }))
        };
        color.put_pixel(x, y, shade(color.get_pixel(x, y).0));
        clay.put_pixel(x, y, shade([210, 220, 238]));
    }
    [color, clay]
}

#[test]
#[ignore = "writes original procedural models and PNG examples to a new directory"]
fn character_gallery() {
    let root = PathBuf::from(std::env::var_os("SKEUOS_GALLERY").unwrap());
    fs::create_dir(&root).unwrap();
    for (name, ch) in [
        (
            "ember",
            Character {
                warm: true,
                width: 0.157,
                spacing: 0.112,
                eyes: 0.817,
                lips: 0.726,
            },
        ),
        (
            "tide",
            Character {
                warm: false,
                width: 0.175,
                spacing: 0.128,
                eyes: 0.805,
                lips: 0.715,
            },
        ),
    ] {
        let dir = root.join(name);
        fs::create_dir(&dir).unwrap();
        let bytes = ch.model();
        let src = read(&bytes).unwrap();
        let (guides, reference) = ch.guides(&bytes, &src);
        fs::write(dir.join("source.glb"), &bytes).unwrap();
        fs::write(dir.join("front.png"), &reference).unwrap();
        fs::write(
            dir.join("guides.json"),
            serde_json::to_vec_pretty(&guides).unwrap(),
        )
        .unwrap();
        let output = guides
            .expression_rig(&bytes, &reference, Relief::default())
            .unwrap();
        fs::write(dir.join("rig.glb"), &output).unwrap();
        let rig = read(&output).unwrap();
        eye_study::compare(&ch, &bytes, &guides, &reference, &rig, &dir);
        turntable::review(&src, &rig, &guides, &dir);
        let panels: [[usize; 2]; 3] =
            serde_json::from_value(rig.doc["meshes"][0]["extras"]["facePanelTriangles"].clone())
                .unwrap();
        println!(
            "{name}: {} vertices, {} triangles",
            rig.points.len(),
            rig.faces.len()
        );
        let frame = Frame {
            center: [0., ch.eyes - 0.031, 0.],
            span: 0.91 * ch.spacing * 2.46,
        };
        let mut preview = RgbImage::new(384 * 3, 280);
        for (index, (label, angle, w)) in [
            ("rest", 0., vec![]),
            (
                "wink",
                -12.,
                vec![(0, 1.), (2, 0.6), (3, 0.9), (4, 0.56), (10, 0.98)],
            ),
            (
                "speech",
                12.,
                vec![(4, 1.), (5, 1.), (9, 1.), (13, 0.8), (14, 0.72)],
            ),
            ("blink", 0., vec![(0, 1.), (1, 1.)]),
            ("open", 0., vec![(4, 1.)]),
            ("look", 0., vec![(6, 1.), (10, 1.)]),
        ]
        .into_iter()
        .enumerate()
        {
            let [color, clay] = render(&rig, &frame, angle, &w);
            if index < 3 {
                image::imageops::replace(&mut preview, &color, index as i64 * 384, -47);
            }
            color.save(dir.join(format!("{label}.png"))).unwrap();
            clay.save(dir.join(format!("{label}-clay.png"))).unwrap();
        }
        preview.save(dir.join("gallery.png")).unwrap();
        if ch.warm {
            film(&rig, &frame, dir.join("motion.png"));
        }
        render(&src, &frame, 0., &[])[1]
            .save(dir.join("source-clay.png"))
            .unwrap();
        assert!(panels.iter().all(|[lo, hi]| hi > lo));
    }
}

// Sample the actual exported animation. Add a blink, gaze and a small
// camera orbit so the moving surfaces can be inspected off-axis too.
fn film(rig: &Analysis, frame: &Frame, path: PathBuf) {
    let sampler = &rig.doc["animations"][0]["samplers"][0];
    let floats = |key: &str| {
        let a = &rig.doc["accessors"][sampler[key].as_u64().unwrap() as usize];
        view(
            &rig.doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize],
            rig.bin,
        )
        .unwrap()
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect::<Vec<_>>()
    };
    let times = floats("input");
    let weights = floats("output");
    let channels = weights.len() / times.len();
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(fs::File::create_new(path).unwrap()),
        384,
        280,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_animated(42, 0).unwrap();
    encoder.set_frame_delay(1, 14).unwrap();
    let mut writer = encoder.write_header().unwrap();
    for i in 0..42 {
        let t = i as f32 / 14.;
        let end = times.partition_point(|&s| s <= t).min(times.len() - 1);
        let u = ((t - times[end - 1]) / (times[end] - times[end - 1])).min(1.);
        let mut w = vec![];
        for k in 0..channels {
            let v = weights[(end - 1) * channels + k] * (1. - u) + weights[end * channels + k] * u;
            if v > 0. {
                w.push((k, v));
            }
        }
        let gaze = (TAU * i as f64 / 42.).sin() as f32;
        let blink = (1. - (i as f32 - 20.).abs() / 2.).max(0.);
        w.extend([(0, blink), (1, blink), (2, 0.45 * gaze.abs())]);
        for side in [5, 9] {
            w.push((if gaze > 0. { side + 1 } else { side }, gaze.abs()));
        }
        let [color, _] = render(rig, frame, -8. * gaze as f64, &w);
        writer
            .write_image_data(&color.as_raw()[47 * 384 * 3..327 * 384 * 3])
            .unwrap();
    }
    writer.finish().unwrap();
}
