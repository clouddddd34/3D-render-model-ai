//! Illustrated eyes for expression rigs. The eye panel carries the pigment
//! and glints. The moving upper lid carries the lash line and its tips.
use super::*;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EyeStyle {
    pub iris: [u8; 3],
    pub size: f64,
    pub shine: f64,
    pub lashes: f64,
    pub brows: f64,
}

impl Default for EyeStyle {
    fn default() -> Self {
        Self {
            iris: [236, 169, 53],
            size: 1.,
            shine: 0.95,
            lashes: 0.8,
            brows: 0.65,
        }
    }
}

const TILE: u32 = 224;
pub(super) const HEIGHT: u32 = 2 * TILE;
const SCALE: f64 = 420.;

impl Atlas {
    // Like strip(), express V in source-image heights until neutral() packs the GLB.
    pub(super) fn eye_uv(&self, index: usize, [x, y]: XY) -> [f32; 2] {
        let top = self.height + 256 + TILE * index as u32;
        [
            ((224. + SCALE * x) / self.pixels.width() as f64) as f32,
            ((top as f64 + 94. + SCALE * y) / self.height as f64) as f32,
        ]
    }
}

impl EyeStyle {
    pub(super) fn validate(self) -> Check<()> {
        if !(0.75..=1.2).contains(&self.size)
            || [self.shine, self.lashes, self.brows]
                .iter()
                .any(|v| !(0.0..=1.).contains(v))
        {
            return Err("Use iris size 0.75–1.2 and shine, lashes and brows from 0 to 1.");
        }
        Ok(())
    }

    pub(super) fn paint(self, atlas: &mut Atlas) {
        for i in 0..2 {
            let top = atlas.height + 256 + TILE * i;
            for y in 0..TILE {
                for x in 0..448 {
                    let q = [(x as f64 - 223.5) / SCALE, (y as f64 - 93.5) / SCALE];
                    atlas.pixels.put_pixel(x, top + y, Rgb(self.panel(i, q)));
                }
            }
        }
    }

    fn panel(self, i: u32, [x, y]: XY) -> Color {
        let lid = y + 0.146 * (1. - 4. * x * x);
        let white = blend(
            [255, 248, 243],
            [169, 138, 166],
            0.72 * smooth((0.125 - lid) / 0.1) + 0.27 * smooth((x.abs() - 0.24) / 0.24),
        );
        // Both pupils turn slightly inward. Keep the light on the same side.
        let u = (x - if i == 0 { 0.012 } else { -0.012 }) / (0.203 * self.size);
        let v = (y - 0.024) / (0.215 * self.size);
        let r = u.hypot(v);
        if r >= 1.02 {
            return white;
        }
        let ink = [36, 20, 43];
        let angle = v.atan2(u);
        let fibres = (angle * 43. + r * 3.).cos() * (angle * 17. - r).sin()
            + 0.5 * (angle * 87. + 2. * r).sin();
        let glow = smooth((v + 0.62) / 1.27);
        let mut iris = blend(ink, self.iris, 0.19 + 0.85 * glow + 0.066 * fibres);
        let light = blend(self.iris, [255, 255, 216], 0.63);
        iris = blend(iris, light, glow * (0.14 + 0.8 * bell((r - 0.76) / 0.13)));
        iris = blend(iris, ink, 0.94 * smooth((r - 0.84) / 0.105));
        let pupil = (u / 0.37).hypot((v + 0.035) / 0.51);
        iris = blend(iris, ink, 0.55 * bell((pupil - 1.) / 0.16));
        iris = blend(
            iris,
            blend([24, 13, 35], self.iris, 0.22 * smooth(v * 2.6)),
            smooth((1.03 - pupil) / 0.09),
        );
        iris = blend(iris, [31, 21, 46], 0.42 * smooth((-v - 0.18) / 0.3));
        for (a, b, radius, power) in [
            (-0.39, -0.31, 0.186, 1.),
            (-0.12, -0.48, 0.056, 0.91),
            (0.49, 0.34, 0.088, 0.97),
            (0.32, 0.49, 0.036, 0.9),
            (-0.51, 0.47, 0.048, 0.75),
        ] {
            let d = (u - a).hypot(v - b) / radius;
            let intensity = (0.24 * bell(d / 1.65) + smooth((1.09 - d) / 0.23)).min(1.);
            iris = blend(iris, [255, 255, 255], self.shine * power * intensity);
        }
        blend(white, iris, smooth((1.02 - r) / 0.04))
    }

    pub(super) fn line_lids(self, index: usize, strip: &mut RgbImage) {
        // Work in continuous contour coordinates so narrow tips survive
        // between the 64 angular samples, including the repeated seam.
        for (x, y, pixel) in strip.enumerate_pixels_mut() {
            let a = TAU * (x as f64 - 14.5) / (6. * N as f64);
            let outer = if index == 0 { -a.cos() } else { a.cos() };
            let upper = a.sin() > 0.;
            let row = (y as f64 - 14.5) / 6.;
            let sweep = smooth((outer + 0.85) / 1.62);
            let mut width = if upper {
                0.68 + 1.46 * sweep
            } else {
                0.13 + 0.52 * sweep
            };
            if upper {
                for (at, length) in [(0.49, 1.09), (0.72, 1.49), (0.89, 1.93)] {
                    let along = outer - at - 0.041 * (5. - row);
                    width += length * smooth(1. - along.abs() / 0.069);
                }
            }
            let mask = smooth((row - 6.84 + width) / 0.32);
            let ink = if upper { [34, 17, 35] } else { [85, 40, 53] };
            pixel.0 = blend(pixel.0, ink, self.lashes * mask);
        }
    }

    pub(super) fn sculpt_brows(
        self,
        f: &Features,
        mesh: &mut Surface,
        inside: &[bool],
    ) -> Check<()> {
        if self.brows == 0. {
            return Ok(());
        }
        let patches = [Patch::new(f, 0), Patch::new(f, 1)];
        let original = mesh.points.clone();
        for (p, &editable) in mesh.points.iter_mut().zip(inside) {
            if !editable {
                continue;
            }
            for patch in &patches {
                let [x, y] = patch.local(f, *p);
                let t = if patch.index == 0 { -2. * x } else { 2. * x };
                let arc = 0.49 - 0.13 * t * t + 0.047 * t;
                let taper = smooth((1.18 - t.abs()) / 0.61);
                let ridge = bell((y + arc) / 0.092) * smooth((-y - 0.22) / 0.15);
                p[2] += (0.029 * patch.scale * self.brows * taper * ridge) as f32;
            }
        }
        for &tri in &mesh.faces {
            if !tri.iter().any(|&v| inside[v as usize]) {
                continue;
            }
            let a = normal(&original, tri);
            let b = normal(&mesh.points, tri);
            if dot(a, b) <= 0.45 * len(a) * len(b) || !(0.45..=2.2).contains(&(len(b) / len(a))) {
                return Err("Brow relief would fold or stretch the surface. Reduce brows.");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_is_optional_bounded_and_strict() {
        let defaults = serde_json::to_value(Relief::default()).unwrap();
        assert!(defaults.get("eye_style").is_none());
        let settings: Relief = serde_json::from_str(include_str!(
            "../../../../../../../examples/illustrated-eyes.json"
        ))
        .unwrap();
        settings.eye_style.unwrap().validate().unwrap();
        for bad in [
            r#"{"iris":[256,0,0]}"#,
            r#"{"brow":1}"#,
            r#"{"iris":[1,2]}"#,
        ] {
            assert!(serde_json::from_str::<EyeStyle>(bad).is_err());
        }
        for bad in [
            r#"{"size":0.7}"#,
            r#"{"shine":-1}"#,
            r#"{"lashes":2}"#,
            r#"{"brows":1.01}"#,
        ] {
            assert!(
                serde_json::from_str::<EyeStyle>(bad)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
    }

    #[test]
    fn pigment_and_glints_have_independent_controls() {
        let style = EyeStyle::default();
        let matte = EyeStyle { shine: 0., ..style };
        for i in 0..2 {
            let center = if i == 0 { 0.012 } else { -0.012 };
            let at = |u: f64, v: f64| [center + u * 0.203, 0.024 + v * 0.215];
            assert!(style.panel(i, at(0., 0.))[0] < 40);
            assert!(style.panel(i, at(0., 0.74))[0] > 230);
            assert!(style.panel(i, at(0.97, 0.))[0] < 70);
            assert!(style.panel(i, at(1.4, 0.))[2] > 200);
            let spot = at(-0.39, -0.31);
            assert!(style.panel(i, spot)[1] > 235 && matte.panel(i, spot)[1] < 120);
            let small = EyeStyle {
                size: 0.75,
                ..style
            };
            assert!(small.panel(i, at(0.97, 0.))[0] > 200);
        }
    }
}
