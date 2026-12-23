//! Orthographic face registration. Input points are in image coordinates
//! (top left origin, +Y down). Only the camera changes, never the GLB.
use super::*;
use crate::checksum;
use std::io::Cursor;
mod cel;
mod hair;
pub use cel::Cel;
pub use hair::Hair;
#[cfg(test)]
mod gallery;
mod sculpt;
#[cfg(test)]
pub(super) mod turntable;
pub use sculpt::{EyeStyle, Head, Profile, Relief, Sculpt, ShapeReport};

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Viseme {
    Rest,
    M,
    A,
    E,
    O,
    L,
    F,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub seconds: f32,
    pub shape: Viseme,
}

pub fn example_speech() -> Vec<Cue> {
    serde_json::from_str(include_str!("../../../../examples/speech.json"))
        .expect("bundled speech cues")
}

fn validate_speech(cues: &[Cue]) -> Check<()> {
    if !(2..=2048).contains(&cues.len())
        || cues[0].seconds != 0.
        || !matches!(cues[0].shape, Viseme::Rest)
        || !matches!(cues.last().unwrap().shape, Viseme::Rest)
        || cues.windows(2).any(|w| {
            !w[1].seconds.is_finite() || w[1].seconds <= w[0].seconds || w[1].seconds > 300.
        })
    {
        return Err(
            "Use 2–2048 timed poses from rest at zero to rest within 300 seconds, in increasing time order.",
        );
    }
    Ok(())
}

type XY = [f64; 2];

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub center: XY,
    pub width: f64,
}

#[derive(Serialize)]
pub struct Views {
    pub source: String,
    pub clay: String,
    pub wire: String,
    pub color: String,
}

#[derive(Serialize)]
pub struct Reference {
    pub checksum: String,
    pub size: [u32; 2],
    pub png: String,
}

fn dimensions(image: &[u8]) -> Check<[u32; 2]> {
    let (w, h) = image::ImageReader::new(Cursor::new(image))
        .with_guessed_format()
        .map_err(|_| "Unknown reference format")?
        .into_dimensions()
        .map_err(|_| "Invalid image")?;
    if w.min(h) < 16 || w.max(h) > 8192 || u64::from(w) * u64::from(h) > 16_777_216 {
        return Err(
            "Use a reference at least 16 pixels per side, up to 16 megapixels and 8192 pixels per side",
        );
    }
    Ok([w, h])
}

pub fn reference(bytes: &[u8]) -> Check<Reference> {
    let size = dimensions(bytes)?;
    let im = texture::decode(bytes)?;
    let mut png = Cursor::new(Vec::new());
    im.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "Could not encode face reference")?;
    Ok(Reference {
        checksum: checksum(bytes),
        size,
        png: STANDARD.encode(png.into_inner()),
    })
}

fn crop_frame(points: &[[f32; 3]], crop: Crop) -> Check<Frame> {
    if !crop.center.iter().all(|p| (0.0..=1.0).contains(p)) || !(0.025..=1.1).contains(&crop.width)
    {
        return Err("Invalid face crop");
    }
    let mut frame = Frame::new(points)?;
    frame.center[0] += (crop.center[0] - 0.5) * frame.span;
    frame.center[1] -= (crop.center[1] - 0.5) * frame.span;
    frame.span *= 0.91 * crop.width;
    Ok(frame)
}

fn surface(bytes: &[u8], crop: Crop) -> Check<(Analysis<'_>, Vec<Hit>)> {
    let src = read(bytes)?;
    if src.points.len() > 1_000_000
        || src.faces.len() > 2_000_000
        || src.doc["asset"]["generator"] != "Creator3D"
        || !cleanup::supported(&src.doc, src.bin, src.points.len(), src.faces.len() * 3)
        || src
            .report
            .quality
            .as_ref()
            .is_none_or(|q| !q.texture_present || q.texture_issue.is_some())
    {
        return Err("Choose an unrigged, textured Studio model within the editing budget");
    }
    let frame = crop_frame(&src.points, crop)?;
    let hits = raster(&src, &src.points, &frame, Camera::Front, None)?;
    if !hits.iter().any(|h| h.face != usize::MAX) {
        return Err("Empty crop. Recenter on the model.");
    }
    Ok((src, hits))
}

pub fn views(bytes: &[u8], crop: Crop) -> Check<Views> {
    let (src, hits) = surface(bytes, crop)?;
    let [clay, wire, color] = shade(&src, &src.points, &hits, |_, _| {})?;
    let encode = |im| texture::encode(im).map(|v| STANDARD.encode(v));
    Ok(Views {
        source: checksum(bytes),
        clay: encode(&clay)?,
        wire: encode(&wire)?,
        color: encode(&color)?,
    })
}

pub(super) fn shade(
    src: &Analysis,
    points: &[[f32; 3]],
    hits: &[Hit],
    mut sampled: impl FnMut(usize, (u32, u32)),
) -> Check<[RgbImage; 3]> {
    let ns = normals(src, points);
    let mut clay = RgbImage::from_pixel(SIZE as u32, SIZE as u32, Rgb([26, 33, 43]));
    let mut wire = clay.clone();
    let mut color = clay.clone();
    let atlas = texture::decode(view(&src.doc["bufferViews"][2], src.bin)?)?;
    let vertices = view(&src.doc["bufferViews"][0], src.bin)?;

    for (k, h) in hits.iter().enumerate() {
        if h.face == usize::MAX {
            continue;
        }
        let f = src.faces[h.face].map(|v| v as usize);
        let n = std::array::from_fn(|j| {
            dot(h.bary, f.map(|i| ns[src.topology.canonical[i] as usize][j]))
        });
        let value = 0.21 + 0.79 * dot(n, [-0.62, 0.40, 0.67]).clamp(0., 1.);
        let rgb = Rgb([223., 230., 242.].map(|v| (v * value) as u8));
        let (x, y) = ((k % SIZE) as u32, (k / SIZE) as u32);
        clay.put_pixel(x, y, rgb);
        let edge =
            (x > 0 && hits[k - 1].face != h.face) || (y > 0 && hits[k - SIZE].face != h.face);
        wire.put_pixel(x, y, if edge { Rgb([25, 62, 78]) } else { rgb });
        let sample = |offset, size: u32| {
            let uv = dot(
                h.bary,
                f.map(|i| {
                    let a = i * 32 + offset;
                    f32::from_le_bytes(vertices[a..a + 4].try_into().unwrap()) as f64
                }),
            );
            ((uv * size as f64) as u32).min(size - 1)
        };
        let uv = (
            sample(24usize, atlas.width()),
            sample(28usize, atlas.height()),
        );
        let [r, g, b, _] = atlas.get_pixel(uv.0, uv.1).0;
        color.put_pixel(x, y, Rgb([r, g, b]));
        sampled(k, uv);
    }

    Ok([clay, wire, color])
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    Visible,
    Uncertain,
    Occluded,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub model: [usize; 2],
    pub reference: XY,
    pub confidence: Confidence,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guides {
    pub source: String,
    pub reference: String,
    pub size: [u32; 2],
    pub crop: Crop,
    // Four eye corners in screen order, two mouth corners, chin.
    pub anchors: [Option<Pair>; 7],
    // Held out: nose tip, two upper eyelids, lip seam center.
    pub checks: [Option<Pair>; 4],
}

#[derive(Serialize)]
pub struct Contact {
    pub triangle: usize,
    pub barycentric: V,
    pub position: V,
    pub projected: XY,
    pub error: f64,
}

#[derive(Serialize)]
pub struct Alignment {
    /// SVG affine matrix mapping the 384-square model view to the reference.
    pub matrix: [f64; 6],
    pub rms: f64,
    pub anchors: Vec<Option<Contact>>,
    pub checks: Vec<Option<Contact>>,
}

impl Pair {
    fn point(&self) -> XY {
        self.model.map(|p| p as f64 + 0.5)
    }
    fn weight(&self) -> f64 {
        match self.confidence {
            Confidence::Visible => 1.,
            Confidence::Uncertain => 0.25,
            Confidence::Occluded => 0.,
        }
    }
}

// Weighted least squares in two dimensions, constrained to uniform scale
// and rotation. A horizontal reflection must never swap the two eyes.
fn similarity(anchors: &[Option<Pair>; 7]) -> Check<[f64; 6]> {
    let pairs: Vec<_> = anchors
        .iter()
        .flatten()
        .filter(|p| p.weight() > 0.)
        .collect();
    let visible = |i: usize| anchors[i].is_some_and(|p| p.weight() > 0.);
    if !(visible(0) || visible(1)) || !(visible(2) || visible(3)) || !(4..7).any(visible) {
        return Err("Mark both eyes and at least one mouth or chin point");
    }
    for range in [0..4, 4..6] {
        let row: Vec<_> = range
            .filter(|&i| visible(i))
            .map(|i| anchors[i].unwrap())
            .collect();
        if row
            .windows(2)
            .any(|w| w[0].model[0] >= w[1].model[0] || w[0].reference[0] >= w[1].reference[0])
        {
            return Err("Place the corners from screen left to right on both images");
        }
    }
    let eye = anchors[..4].iter().flatten().filter(|p| p.weight() > 0.);
    for lower in anchors[4..].iter().flatten().filter(|p| p.weight() > 0.) {
        if eye
            .clone()
            .any(|p| lower.model[1] <= p.model[1] || lower.reference[1] <= p.reference[1])
        {
            return Err("Place the mouth and chin below the eyes on both images");
        }
    }
    let sum = pairs.iter().map(|p| p.weight()).sum::<f64>();
    let mean = |f: fn(&Pair) -> XY| -> XY {
        std::array::from_fn(|i| pairs.iter().map(|p| p.weight() * f(p)[i]).sum::<f64>() / sum)
    };
    let [x, y] = mean(Pair::point);
    let [u, v] = mean(|p| p.reference);
    let (mut a, mut b, mut xx, mut xy, mut yy) = (0., 0., 0., 0., 0.);
    let (mut uu, mut uv, mut vv) = (0., 0., 0.);
    for p in pairs {
        let [px, py] = p.point();
        let (dx, dy) = (px - x, py - y);
        let (du, dv) = (p.reference[0] - u, p.reference[1] - v);
        let w = p.weight();
        xx += w * dx * dx;
        xy += w * dx * dy;
        yy += w * dy * dy;
        uu += w * du * du;
        uv += w * du * dv;
        vv += w * dv * dv;
        a += w * (dx * du + dy * dv);
        b += w * (dx * dv - dy * du);
    }
    let energy = xx + yy;
    if energy < 1.
        || xx * yy - xy * xy < 0.001 * energy * energy
        || uu + vv < 1.
        || uu * vv - uv * uv < 0.001 * (uu + vv).powi(2)
    {
        return Err("Spread guides across both eyes and lower face");
    }
    a /= energy;
    b /= energy;
    if a <= 0. || a.hypot(b) < 0.001 {
        return Err("Check point order and face orientation");
    }
    Ok([a, b, -b, a, u - a * x + b * y, v - b * x - a * y])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks() -> [Option<Pair>; 7] {
        [
            [10, 10],
            [20, 10],
            [40, 10],
            [50, 10],
            [20, 35],
            [40, 35],
            [30, 50],
        ]
        .map(|model| {
            let [x, y] = model.map(|q| q as f64 + 0.5);
            Some(Pair {
                model,
                reference: [2. * x - 0.25 * y + 15., 0.25 * x + 2. * y + 9.],
                confidence: Confidence::Visible,
            })
        })
    }

    #[test]
    fn recover_camera_and_exclude_hidden_points() {
        let mut pairs = marks();
        let expected = [2., 0.25, -0.25, 2., 15., 9.];
        let error = |p: &_| {
            similarity(p)
                .unwrap()
                .iter()
                .zip(expected)
                .map(|(v, e)| (v - e).abs())
                .sum::<f64>()
        };
        assert!(error(&pairs) < 1e-10);
        pairs[6].as_mut().unwrap().reference[1] += 16.;
        let full = error(&pairs);
        pairs[6].as_mut().unwrap().confidence = Confidence::Uncertain;
        assert!(error(&pairs) < full);
        pairs[6].as_mut().unwrap().confidence = Confidence::Occluded;
        assert!(error(&pairs) < 1e-10);
    }

    #[test]
    fn reject_reversals_and_inadequate_coverage() {
        let mut pairs = marks();
        pairs.swap(0, 1);
        assert!(similarity(&pairs).is_err());
        pairs = marks();
        for p in pairs.iter_mut().flatten() {
            p.reference[1] = 1.;
        }
        assert!(similarity(&pairs).is_err());
        pairs = marks();
        pairs[..2].fill(None);
        assert!(similarity(&pairs).is_err());
    }
}

impl Guides {
    pub fn align(&self, bytes: &[u8], image: &[u8]) -> Check<Alignment> {
        Ok(self.registration(bytes, image)?.0)
    }

    fn registration<'a>(
        &self,
        bytes: &'a [u8],
        image: &[u8],
    ) -> Check<(Alignment, Analysis<'a>, Vec<Hit>)> {
        if checksum(bytes) != self.source
            || checksum(image) != self.reference
            || dimensions(image)? != self.size
        {
            return Err("The model or reference changed. Reopen face alignment.");
        }
        for p in self.anchors.iter().chain(&self.checks).flatten() {
            if p.model.iter().any(|&k| k >= SIZE)
                || (0..2).any(|i| !(0.0..self.size[i] as f64).contains(&p.reference[i]))
            {
                return Err("Guide outside the image");
            }
        }
        let matrix = similarity(&self.anchors)?;
        let [a, b, c, d, e, f] = matrix;
        let (src, hits) = surface(bytes, self.crop)?;
        let contact = |entry: &Option<Pair>| -> Check<Option<Contact>> {
            let Some(p) = entry.filter(|p| p.weight() > 0.) else {
                return Ok(None);
            };
            let hit = hits[p.model[1] * SIZE + p.model[0]];
            let face = src
                .faces
                .get(hit.face)
                .ok_or("A guide is on the background. Move it onto the face.")?;
            let position = std::array::from_fn(|k| {
                dot(hit.bary, face.map(|i| src.points[i as usize][k] as f64))
            });
            let [x, y] = p.point();
            let projected = [a * x + c * y + e, b * x + d * y + f];
            let error = (projected[0] - p.reference[0]).hypot(projected[1] - p.reference[1]);
            Ok(Some(Contact {
                triangle: hit.face,
                barycentric: hit.bary,
                position,
                projected,
                error,
            }))
        };
        let anchors = self
            .anchors
            .iter()
            .map(contact)
            .collect::<Check<Vec<_>>>()?;
        let checks = self.checks.iter().map(contact).collect::<Check<Vec<_>>>()?;
        let n = anchors.iter().flatten().count();
        let rms = (anchors
            .iter()
            .flatten()
            .map(|c| c.error.powi(2))
            .sum::<f64>()
            / n as f64)
            .sqrt();
        Ok((
            Alignment {
                matrix,
                rms,
                anchors,
                checks,
            },
            src,
            hits,
        ))
    }
}
