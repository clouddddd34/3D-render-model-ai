//! Extend the one indexed primitive. Hair occupies a replaceable suffix of
//! the vertex, triangle, skin and texture data. Sparse morphs stay untouched.
use super::*;
use serde_json::Value;

impl Hair {
    fn paint(self, atlas: &mut RgbImage) {
        for j in 0..ROWS {
            let t = ((j as f64 - 11.5) / 296.).clamp(0., 1.);
            for i in 0..512 {
                let tile = i / 64;
                let u = (((i % 64) as f64 - 31.5) / 27.).clamp(-1., 1.);
                let seed = tile as f64 * 5.7;
                let fibre = (u * 18. + t * 4. + seed).cos() * 0.046
                    + (u * 51. + seed - t * 2.).cos() * 0.019;
                let shade = if tile == 7 {
                    0.61 - 0.18 * t
                } else {
                    0.98 + 0.052 * seed.sin() + fibre
                        - 0.32 * u.abs().powf(2.2)
                        - 0.29 * smooth((u.abs() - 0.84) / 0.15)
                        - 0.18 * smooth((t - 0.78) / 0.21)
                };
                let line = 0.51 + 0.047 * seed.sin() + 0.023 * u - 0.036 * u * u;
                let band = 0.021 + 0.009 * (u * 12. + seed).cos();
                let gleam = if tile == 7 {
                    0.
                } else {
                    let d = (t - line).abs();
                    self.shine
                        * (0.32 * (-(d / 0.125).powi(2)).exp() + 0.45 * smooth((band - d) / 0.017))
                        * (1. - u.abs().powi(4))
                        * (0.88 + 2. * fibre)
                };
                let color = std::array::from_fn(|k| {
                    mix(
                        self.color[k] as f64 * shade,
                        self.highlight[k] as f64,
                        gleam,
                    ) as u8
                });
                atlas.put_pixel(i, atlas.height() - ROWS + j, Rgb(color));
            }
        }
    }

    pub fn apply(&self, bytes: &[u8]) -> Check<Vec<u8>> {
        self.validate()?;
        let src = read(bytes)?;
        let mut doc = src.doc;
        let mut data = layout(&doc, src.bin, src.points.len(), src.faces.len())?;
        let skin = &doc["skins"][0];
        let head = skin["joints"]
            .as_array()
            .ok_or(RIG)?
            .iter()
            .position(|id| {
                id.as_u64()
                    .is_some_and(|n| doc["nodes"][n as usize]["name"] == "head")
            })
            .filter(|&i| i < 256)
            .ok_or(RIG)? as u8;
        let extra = &doc["meshes"][0]["extras"];
        let original = texture::decode(&data[2])?;
        let (width, height) = original.dimensions();
        if width < 512 || width > 4096 || height > 5120 {
            return Err(RIG);
        }
        let replacing = extra.get("hairStart").is_some();
        let [nv, nf, base] = if replacing {
            serde_json::from_value::<[usize; 3]>(extra["hairStart"].clone()).map_err(|_| RIG)?
        } else {
            [src.points.len(), src.faces.len(), height as usize]
        };
        if nv == 0
            || nf == 0
            || nv > src.points.len()
            || nf > src.faces.len()
            || base < 256
            || base > height as usize
            || (replacing && base + ROWS as usize != height as usize)
            || src.faces[..nf].iter().flatten().any(|&i| i as usize >= nv)
            || src.faces[nf..].iter().flatten().any(|&i| (i as usize) < nv)
        {
            return Err(RIG);
        }
        let scalp = Scalp::fit(&src.points[..nv], extra, *self)?;
        let hair = self.build(&scalp);
        let count = nv + hair.points.len();
        if replacing && (count != src.points.len() || nf + hair.faces.len() != src.faces.len()) {
            return Err(RIG);
        }
        let mut atlas = RgbImage::from_fn(width, base as u32 + ROWS, |x, y| {
            if y < base as u32 {
                let [r, g, b, _] = original.get_pixel(x, y).0;
                Rgb([r, g, b])
            } else {
                Rgb([0; 3])
            }
        });
        self.paint(&mut atlas);
        data[2] = texture::encode(&atlas)?;
        data[0].truncate(nv * 32);
        data[1].truncate(nf * 12);
        data[3].truncate(nv * 4);
        data[4].truncate(nv * 16);
        if !replacing {
            for v in data[0].chunks_exact_mut(32) {
                let y = f32::from_le_bytes(v[28..32].try_into().unwrap());
                v[28..32]
                    .copy_from_slice(&(y * height as f32 / atlas.height() as f32).to_le_bytes());
            }
        }

        let mut normals = vec![[0.; 3]; hair.points.len()];
        for &face in &hair.faces {
            let n = normal(&hair.points, face);
            for i in face {
                let idx = i as usize;
                normals[idx] = offset(normals[idx], n, 1.);
                data[1].extend((nv as u32 + i).to_le_bytes());
            }
        }
        for (i, &p) in hair.points.iter().enumerate() {
            if len(normals[i]) < 1e-14 {
                return Err(FIT);
            }
            let [u, v] = hair.uv[i];
            let uv = [u / width as f32, (base as f32 + v) / atlas.height() as f32];
            data[0].extend(
                p.into_iter()
                    .chain(unit(normals[i]).map(|v| v as f32))
                    .chain(uv)
                    .flat_map(f32::to_le_bytes),
            );
            data[3].extend([head, 0, 0, 0]);
            data[4].extend([1_f32, 0., 0., 0.].into_iter().flat_map(f32::to_le_bytes));
        }
        let mut points = src.points[..nv].to_vec();
        points.extend(&hair.points);
        let (lo, hi) = bounds(&points);
        for i in [0, 1, 2, 4, 5] {
            doc["accessors"][i]["count"] = json!(count);
        }
        // A sparse accessor still spans the full primitive. Appended
        // vertices have no entries in its sparse index list, hence zero delta.
        for target in doc["meshes"][0]["primitives"][0]["targets"]
            .clone()
            .as_array()
            .unwrap()
        {
            for key in ["POSITION", "NORMAL"] {
                let id = target[key].as_u64().ok_or(RIG)? as usize;
                doc["accessors"][id]["count"] = json!(count);
            }
        }
        doc["accessors"][0]["min"] = json!(lo);
        doc["accessors"][0]["max"] = json!(hi);
        doc["accessors"][3]["count"] = json!(data[1].len() / 4);
        doc["meshes"][0]["extras"]["hairStyle"] = json!(self);
        doc["meshes"][0]["extras"]["hairStart"] = json!([nv, nf, base]);
        let mut bin = vec![];
        for (i, v) in doc["bufferViews"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            bin.resize(bin.len().next_multiple_of(4), 0);
            let bytes = if i < 5 {
                data[i].as_slice()
            } else {
                view(v, src.bin)?
            };
            v["byteOffset"] = json!(bin.len());
            v["byteLength"] = json!(bytes.len());
            bin.extend(bytes);
        }
        let out = cleanup::encode(doc, bin)?;
        let after = read(&out)?;
        let (a, b) = (&src.topology, &after.topology);
        if b.boundary != a.boundary
            || b.degenerate != a.degenerate
            || b.non_manifold != a.non_manifold
            || b.winding != a.winding
            || b.components != a.components + if replacing { 0 } else { hair.parts }
            || after
                .report
                .quality
                .is_none_or(|q| q.texture_issue.is_some())
        {
            return Err("The hair did not close cleanly. Adjust the cut or choose another head.");
        }
        Ok(out)
    }
}

// Only accept the Skeuos interleaved layout with sparse, zero-based morphs.
fn layout(doc: &Value, bin: &[u8], nv: usize, nf: usize) -> Check<Vec<Vec<u8>>> {
    let p = &doc["meshes"][0]["primitives"][0];
    let targets = p["targets"].as_array().ok_or(RIG)?;
    let a = &doc["accessors"];
    let views = doc["bufferViews"].as_array().ok_or(RIG)?;
    if views.len() < 6
        || views.len() > 128
        || views[0]["byteStride"] != 32
        || p["attributes"]
            != json!({"POSITION":0,"NORMAL":1,"TEXCOORD_0":2,"JOINTS_0":4,"WEIGHTS_0":5})
        || p["indices"] != 3
        || doc["images"][0]["bufferView"] != 2
        || doc["images"][0]["mimeType"] != "image/png"
        || targets.len() != 15
        || doc["nodes"][0]["skin"] != 0
        || a[2]["byteOffset"] != 24
        || ![0, 1, 2, 4, 5].iter().all(|&i: &usize| a[i]["count"] == nv)
        || !targets.iter().all(|t| {
            ["POSITION", "NORMAL"].iter().all(|&name| {
                t[name].as_u64().is_some_and(|id| {
                    a[id as usize]["count"] == nv
                        && a[id as usize]["sparse"].is_object()
                        && a[id as usize].get("bufferView").is_none()
                })
            })
        })
    {
        return Err(RIG);
    }
    let mut end = 0;
    for v in views {
        let data = view(v, bin)?;
        let start = v["byteOffset"].as_u64().ok_or(RIG)? as usize;
        if start < end {
            return Err(RIG);
        }
        end = start + data.len();
    }
    for (i, id, kind) in [
        (0usize, 0, 5126),
        (1, 0, 5126),
        (2, 0, 5126),
        (3, 1, 5125),
        (4, 3, 5121),
        (5, 4, 5126),
    ] {
        if a[i]["bufferView"] != id || a[i]["componentType"] != kind {
            return Err(RIG);
        }
    }
    let mut data = Vec::new();
    for (i, expected) in [32 * nv, 12 * nf, 0, 4 * nv, 16 * nv]
        .into_iter()
        .enumerate()
    {
        let bytes = view(&views[i], bin)?;
        if expected != 0 && bytes.len() != expected {
            return Err(RIG);
        }
        data.push(bytes.to_vec());
    }
    Ok(data)
}
