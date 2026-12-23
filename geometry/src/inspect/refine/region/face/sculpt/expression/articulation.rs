//! Local articulation on top of the contour patches. Distances are
//! fractions of the eye or mouth width. Positive local Y points down.
use super::*;
use crate::face::{Cue, Viseme};
use serde_json::Value;

const TEETH: usize = 8;
pub(super) const PARTS: usize = 2 * TEETH + 1;

impl Patch {
    // Rotate the middle of the curved eye surface about a virtual center
    // behind it. Taper motion to zero at the stitched perimeter. One pair
    // of positive weights per axis keeps glTF playback portable.
    pub(super) fn gaze(&self, f: &Features, x: f64, v: f64, illustrated: bool, m: &mut Motion) {
        let arc = 1. - 4. * x * x;
        let y = 0.21 * arc * v;
        let z = 0.40 + 0.042 * arc * (1. - v * v);
        for k in 0..4 {
            // A large illustrated iris should turn as a unit through the
            // pupil. Absorb more of the horizontal stretch in the sclera.
            let falloff = if illustrated && k < 2 {
                smooth((0.5 - x.abs()) / 0.35) * (1. - v.powi(4))
            } else {
                arc * arc * (1. - v * v)
            };
            let (axis, angle) = match k {
                0 => (x, -0.205_f64),
                1 => (x, 0.205),
                2 => (y, -0.106),
                _ => (y, 0.106),
            };
            let (s, c) = angle.sin_cos();
            let step = falloff * (axis * (c - 1.) + z * s);
            let depth = falloff * (z * (c - 1.) - axis * s);
            let (dx, dy) = if k < 2 { (step, 0.) } else { (0., step) };
            m[5 + 4 * self.index + k] = self.down(f, dx, dy + dx * self.slope, depth);
        }
    }

    // The dental arches follow the same sampled depth as the lip rims.
    // Each tooth and the tongue are closed solids with distinct UV swatches.
    pub(super) fn oral_parts(
        &self,
        f: &Features,
        mesh: &mut Surface,
        motion: &mut Vec<Motion>,
        atlas: &mut Atlas,
    ) -> Check<()> {
        for (j, color) in [[244, 229, 207], [210, 185, 163], [189, 73, 89]]
            .into_iter()
            .enumerate()
        {
            for y in 0..64 {
                for x in 432..496 {
                    atlas
                        .pixels
                        .put_pixel(x, atlas.height + 16 + j as u32 * 76 + y, Rgb(color));
                }
            }
        }
        const SIDES: usize = 16;
        const STACKS: usize = 10;
        for part in 0..PARTS {
            let row = part / TEETH;
            let tongue = row == 2;
            let center = (part % TEETH) as f64 - 3.5;
            let start = mesh.points.len() as u32;
            let uv = [
                464. / atlas.pixels.width() as f32,
                1. + (48. + row as f32 * 76.) / atlas.height as f32,
            ];
            for lat in 0..=STACKS {
                let (h, r) = ((lat as f64 / STACKS as f64 - 0.5) * TAU * 0.5).sin_cos();
                for lon in 0..if lat == 0 || lat == STACKS { 1 } else { SIDES } {
                    let (s, c) = (lon as f64 * TAU / SIDES as f64).sin_cos();
                    let round = |v: f64| v.signum() * v.abs().powf(if tongue { 1. } else { 0.55 });
                    let (a, b, d) = (round(c * r), -round(h), round(s * r));
                    let x = if tongue {
                        0.30 * a
                    } else {
                        0.091 * center + 0.044 * a
                    };
                    let arc = 1. - 4. * x * x;
                    let (y, depth) = match row {
                        0 => (-0.026 + 0.057 * b, -0.109 + 0.018 * d),
                        1 => (0.074 + 0.021 * b, -0.117 + 0.013 * d),
                        _ => (0.078 + 0.041 * b, -0.158 + 0.017 * d),
                    };
                    let rim = self.sample(mesh, [x, 0.])?.0 + self.scale * arc * 0.041;
                    let p = self.world(f, [x, arc * y], rim + self.scale * depth);
                    let mut m = STILL;
                    if row > 0 {
                        m[4] = self.down(f, 0., arc * if tongue { 0.012 } else { 0.032 }, -0.004);
                    }
                    if tongue {
                        let tip = arc * (0.94 + 0.06 * d);
                        m[14] = self.down(f, 0., -0.075 * tip, 0.005 * tip);
                    }
                    vertex(mesh, motion, p, uv, m);
                }
            }
            let id = |j: usize, i: usize| {
                start
                    + match j {
                        0 => 0,
                        STACKS => (1 + (STACKS - 1) * SIDES) as u32,
                        _ => (1 + (j - 1) * SIDES + i % SIDES) as u32,
                    }
            };
            for j in 0..STACKS {
                for i in 0..SIDES {
                    let [a, b, c, d] = [id(j, i), id(j + 1, i), id(j + 1, i + 1), id(j, i + 1)];
                    if b != c {
                        mesh.faces.push([a, b, c]);
                    }
                    if a != d {
                        mesh.faces.push([a, c, d]);
                    }
                }
            }
        }
        Ok(())
    }
}

fn weights(shape: Viseme) -> [f32; NAMES.len()] {
    use Viseme::*;
    let mut w = [0.; NAMES.len()];
    let [smile, jaw, round, tongue] = match shape {
        Rest => [0.; 4],
        M => [0., 0., 0.35, 0.],
        A => [0.12, 1., 0., 0.],
        E => [0.81, 0.48, 0., 0.],
        O => [0., 0.84, 1., 0.],
        L => [0.12, 0.72, 0., 1.],
        F => [0.18, 0.25, 0.1, 0.],
    };
    w[3] = smile;
    w[4] = jaw;
    w[13] = round;
    w[14] = tongue;
    w
}

fn scalar(doc: &mut Value, bin: &mut Vec<u8>, values: impl Iterator<Item = f32>) -> usize {
    let start = bin.len();
    let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
    for x in values {
        min = min.min(x);
        max = max.max(x);
        bin.extend(x.to_le_bytes());
    }
    let size = bin.len() - start;
    let views = doc["bufferViews"].as_array_mut().unwrap();
    let view = views.len();
    views.push(json!({"buffer":0,"byteOffset":start,"byteLength":size}));
    let list = doc["accessors"].as_array_mut().unwrap();
    let id = list.len();
    list.push(json!({"bufferView":view,"type":"SCALAR","componentType":5126,"count":size/4,"min":[min],"max":[max]}));
    id
}

pub(super) fn animate(doc: &mut Value, bin: &mut Vec<u8>, speech: &[Cue]) -> Check<()> {
    let input = scalar(doc, bin, speech.iter().map(|c| c.seconds));
    let output = scalar(doc, bin, speech.iter().flat_map(|c| weights(c.shape)));
    doc["animations"] = json!([{"name":"Speech","samplers":[{"input":input,"output":output,"interpolation":"LINEAR"}],
        "channels":[{"sampler":0,"target":{"node":0,"path":"weights"}}]}]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timed_cues_require_neutral_endpoints_and_strict_time() {
        let mut clip = crate::face::example_speech();
        assert!(crate::face::validate_speech(&clip).is_ok());
        assert_eq!(weights(clip[0].shape), [0.; NAMES.len()]);
        clip[1].seconds = 0.;
        assert!(crate::face::validate_speech(&clip).is_err());
        clip[1].seconds = 0.1;
        clip.last_mut().unwrap().shape = Viseme::L;
        assert!(crate::face::validate_speech(&clip).is_err());
        assert!(crate::face::validate_speech(&[]).is_err());
    }
}
