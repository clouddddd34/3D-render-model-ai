//! Host-selected visual inputs. Only bounded, re-encoded previews leave the process.
use super::*;
use image::{GrayImage, Luma, RgbaImage, imageops};
use serde_json::{Value, json};

pub struct SharedReference {
    pub camera: Camera,
    pub png: String,
    pub size: [u32; 2],
    mask: Option<GrayImage>,
}

impl SharedReference {
    pub fn load(bytes: &[u8], camera: Camera, sheet: bool) -> Check<Vec<Self>> {
        let mut original = texture::decode(bytes)?;
        let (w, h) = original.dimensions();
        if w < 16 || h < 16 || u64::from(w) * u64::from(h) > 16_777_216 {
            return Err("Use an image at least 16 pixels per side, up to 16 megapixels.");
        }
        // Remove hidden RGB before filtering, even when displaying an image with no usable mask.
        for p in original.pixels_mut() {
            if p[3] == 0 {
                p.0 = [0; 4];
            }
        }
        let mut matte = original.clone();
        if matte.pixels().all(|p| p[3] == 255) {
            crate::matte::remove_uniform_background(&mut matte);
        }
        if sheet {
            split_sheet(&matte)?
                .into_iter()
                .zip(CAMERAS)
                .map(|((l, r), view)| {
                    let pad = (w / 200).max(1);
                    let start = l.saturating_sub(pad);
                    let width = (r + pad).min(w) - start;
                    let crop =
                        |img: &RgbaImage| imageops::crop_imm(img, start, 0, width, h).to_image();
                    Self::prepare(view, &crop(&original), &crop(&matte))
                })
                .collect()
        } else {
            Ok(vec![Self::prepare(camera, &original, &matte)?])
        }
    }

    fn prepare(camera: Camera, original: &RgbaImage, matte: &RgbaImage) -> Check<Self> {
        let (w, h) = original.dimensions();
        let scale = (960. / w.max(h) as f64).min(1.);
        let width = (w as f64 * scale).round().max(1.) as u32;
        let height = (h as f64 * scale).round().max(1.) as u32;
        let display = RgbImage::from_fn(w, h, |x, y| {
            let p = original.get_pixel(x, y);
            let alpha = p[3] as u32;
            Rgb(std::array::from_fn(|c| {
                ((p[c] as u32 * alpha + 128 * (255 - alpha)) / 255) as u8
            }))
        });
        let preview = imageops::thumbnail(&display, width, height);
        let raw = GrayImage::from_fn(w, h, |x, y| Luma([matte.get_pixel(x, y)[3]]));
        let mask = normalize(&raw);
        Ok(Self {
            camera,
            png: STANDARD.encode(texture::encode(&preview)?),
            size: [width, height],
            mask,
        })
    }

    pub fn compare(&self, bytes: &[u8]) -> Check<(Value, Vec<String>)> {
        let src = read(bytes)?;
        let frame = Frame::new(&src.points)?;
        let hits = raster(&src, &src.points, &frame, self.camera, None)?;
        let mut render = RgbImage::from_pixel(SIZE as u32, SIZE as u32, Rgb([24, 29, 39]));
        let mut raw = GrayImage::new(SIZE as u32, SIZE as u32);
        let shades: Vec<_> = src
            .faces
            .iter()
            .map(|&f| {
                let v = normal(&src.points, f);
                let n = self.camera.project(v.map(|c| c / len(v).max(1e-30)));
                let light = 0.33 + 0.67 * dot(n, [-0.38, -0.56, 0.74]).clamp(0., 1.);
                Rgb([219., 227., 242.].map(|c| (c * light) as u8))
            })
            .collect();
        for ((p, m), hit) in render.pixels_mut().zip(raw.pixels_mut()).zip(hits) {
            if hit.face != usize::MAX {
                *p = shades[hit.face];
                m[0] = 255;
            }
        }
        let mut images = vec![self.png.clone(), STANDARD.encode(texture::encode(&render)?)];
        let mut info = json!({"camera":self.camera,"order":["reference","render"],"silhouetteIoU":null,
            "note":"No reliable foreground. Compare visually or use a transparent cutout."});
        if let (Some(target), Some(actual)) = (&self.mask, normalize(&raw)) {
            let mut both = 0;
            let mut missing = 0;
            let mut extra = 0;
            let overlay = RgbImage::from_fn(SIZE as u32, SIZE as u32, |x, y| {
                Rgb(
                    match (
                        target.get_pixel(x, y)[0] > 100,
                        actual.get_pixel(x, y)[0] > 100,
                    ) {
                        (true, true) => {
                            both += 1;
                            [195, 211, 227]
                        }
                        (true, false) => {
                            missing += 1;
                            [65, 221, 202]
                        }
                        (false, true) => {
                            extra += 1;
                            [255, 119, 85]
                        }
                        _ => [24, 29, 39],
                    },
                )
            });
            if both + missing + extra > 0 {
                images.push(STANDARD.encode(texture::encode(&overlay)?));
                info = json!({"camera":self.camera,"order":["reference","render","silhouetteOverlay"],
                    "silhouetteIoU":both as f64/(both+missing+extra) as f64,
                    "referenceOnlyPixels":missing,"modelOnlyPixels":extra,
                    "note":"Centered, independently scaled masks. Teal is missing, coral is extra. Check the matte visually. IoU cannot measure absolute size, depth or likeness."});
            }
        }
        Ok((info, images))
    }
}

// Fit each subject uniformly into a square. Do not stretch axes independently.
fn normalize(raw: &GrayImage) -> Option<GrayImage> {
    let (w, h) = raw.dimensions();
    let (mut l, mut t, mut r, mut b, mut count) = (w, h, 0, 0, 0u64);
    for (x, y, p) in raw.enumerate_pixels() {
        if p[0] > 100 {
            l = l.min(x);
            t = t.min(y);
            r = r.max(x);
            b = b.max(y);
            count += 1;
        }
    }
    if count < 16 || count * 100 >= u64::from(w) * u64::from(h) * 99 || l >= r || t >= b {
        return None;
    }
    let (width, height) = (r - l + 1, b - t + 1);
    let size = SIZE as u32;
    let span = width.max(height);
    let extent = |n: u32| ((n * (size - 32) + span / 2) / span).max(1);
    let (a, b) = (extent(width), extent(height));
    let crop = imageops::crop_imm(raw, l, t, width, height).to_image();
    let resized = imageops::resize(&crop, a, b, imageops::FilterType::Nearest);
    let mut result = GrayImage::new(size, size);
    imageops::replace(
        &mut result,
        &resized,
        ((size - a) / 2).into(),
        ((size - b) / 2).into(),
    );
    Some(result)
}
